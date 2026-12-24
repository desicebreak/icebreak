//! Matrix's session: the signed-in account, its rooms and timelines.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use futures_util::{Stream, StreamExt};
use matrix_sdk::{
    Client, ComposerDraft, ComposerDraftType, Room, RoomMemberships,
    attachment::{AttachmentInfo, BaseFileInfo, BaseImageInfo},
    event_handler::EventHandlerHandle,
    room::{
        MessagesOptions,
        edit::EditedContent,
        reply::{EnforceThread, Reply as ReplyTo},
    },
    ruma::{
        OwnedEventId, OwnedRoomId, OwnedTransactionId, OwnedUserId, UInt, UserId,
        api::client::receipt::create_receipt::v3::ReceiptType,
        events::{
            Mentions, SyncStateEvent,
            receipt::ReceiptThread,
            room::{
                MediaSource,
                member::RoomMemberEventContent,
                message::{
                    AddMentions, MessageType, ReplyWithinThread, RoomMessageEventContent,
                    RoomMessageEventContentWithoutRelation,
                },
                power_levels::UserPowerLevel,
            },
            space::child::SpaceChildEventContent,
        },
    },
    send_queue::SendQueueRoomError,
};
use matrix_sdk_ui::{
    sync_service::State,
    timeline::{
        AttachmentConfig, AttachmentSource, EventSendState, EventTimelineItem, MsgLikeKind,
        SendTarget, Timeline, TimelineBuilder, TimelineDetails, TimelineEventFocusThreadMode,
        TimelineEventItemId, TimelineFocus, TimelineItem, TimelineItemContent,
    },
};
use tokio::{
    sync::{
        broadcast,
        mpsc::{UnboundedReceiver, UnboundedSender},
    },
    task::{AbortHandle, JoinSet},
    time::Instant,
};

use icebreak_media::decoders::{decode_preview, decode_view};
use icebreak_model::{
    chat::{
        Attachment, ChatMember, ChatMessage, ChatRoom, ChatServer, Contact, Delivery,
        MAX_MESSAGE_BYTES, MAX_PREVIEW_DOWNLOAD_BYTES, Picture, Placement, Reaction, Reactor,
        Reacts, Reply, Role, RoomIndex, notification_text, plain_snippet, share_slice,
        sort_members,
    },
    network::Network,
    voice,
};
use icebreak_protocol::chat::{
    AccountCommand, AccountEvent, AccountView, Command, Connection, Direction, Event,
    ForwardFailure, History, MediaCommand, MediaEvent, Notification, PeopleCommand, PeopleEvent,
    RoomCommand, RoomEvent, SignedIn, ViewChanges,
};

use icebreak_protocol::backend::{CallOffer, Which};

use crate::{
    media,
    session::{Session, SessionSync},
};

/// Synapse's default upload limit; the send queue holds the whole file in memory.
const MAX_ATTACHMENT_BYTES: u64 = 50 * 1024 * 1024;
/// How long a recoverable send failure pauses a room's queue before Icebreak retries.
const QUEUE_RETRY: Duration = Duration::from_secs(10);
/// How long bursts of room-list updates coalesce before rebuilding [`room_index`].
const ROOMS_DEBOUNCE: Duration = Duration::from_millis(60);
/// How many events a page of earlier history asks the homeserver for.
const HISTORY_PAGE: u16 = 30;

type Updates = Pin<Box<dyn Stream<Item = ()> + Send>>;

/// The open conversation and the background work that belongs to it.
struct OpenRoom {
    timeline: Arc<Timeline>,
    /// The timeline is a window of older messages around one jumped to,
    /// which live messages don't go in.
    focused: bool,
    /// The room's first message is in the timeline.
    start: bool,
    pictures: HashMap<String, Option<Arc<Picture>>>,
    requested: HashSet<String>,
    visible: HashSet<String>,
    /// Rendered messages keyed by timeline item `unique_id`, reused across updates
    /// when the underlying SDK [`TimelineItem`] and image preview state are unchanged.
    rendered: HashMap<String, CachedRow>,
    // Dropping the set when the room closes cancels its downloads and requests.
    tasks: JoinSet<()>,
    /// The member list being read; a newer membership change replaces it.
    members: Option<AbortHandle>,
}

impl OpenRoom {
    fn id(&self) -> &str {
        self.timeline.room().room_id().as_str()
    }

    /// How the timeline reaches the room's ends, for [`RoomEvent::HistoryLoaded`].
    fn history(&self) -> History {
        History::Loaded {
            start: self.start,
            present: !self.focused,
        }
    }

    /// The oldest event in the timeline that the homeserver has.
    async fn first_event(&self) -> Option<OwnedEventId> {
        self.timeline
            .items()
            .await
            .iter()
            .find_map(|item| item.as_event()?.event_id().map(ToOwned::to_owned))
    }

    async fn has_event(&self, id: &OwnedEventId) -> bool {
        self.timeline
            .items()
            .await
            .iter()
            .any(|item| item.as_event().and_then(|event| event.event_id()) == Some(id))
    }

    /// Shows the messages around `event` in place of the timeline, or with
    /// none the room's newest messages, which follow live ones; `false` when
    /// the homeserver couldn't give them. The SDK keeps the newest messages
    /// in its event cache, so going back to them doesn't load them again.
    async fn refocus(&mut self, event: Option<OwnedEventId>, updates: &mut Updates) -> bool {
        let room = self.timeline.room().clone();
        let focused = event.is_some();
        let builder = match event {
            Some(target) => TimelineBuilder::new(&room).with_focus(TimelineFocus::Event {
                target,
                num_context_events: HISTORY_PAGE,
                thread_mode: TimelineEventFocusThreadMode::Automatic {
                    hide_threaded_events: false,
                },
            }),
            None => TimelineBuilder::new(&room),
        };
        let Ok(timeline) = builder.build().await else {
            return false;
        };
        let (_, stream) = timeline.subscribe().await;
        *updates = Box::pin(stream.map(|_| ()));
        self.timeline = Arc::new(timeline);
        self.focused = focused;
        self.start = false;
        self.rendered.clear();
        true
    }
}

/// Restore the saved session or sign in, with the answers to the fields
/// `homeserver`, `username` and `password`.
pub async fn open(root: PathBuf, which: Which) -> anyhow::Result<Session> {
    match which {
        Which::Saved => Session::restore(root).await,
        Which::SignIn(answers) => {
            Session::login(
                root,
                answers.get("homeserver"),
                answers.get("username"),
                answers.get("password"),
            )
            .await
        }
    }
}

/// Cancels a task when dropped.
struct AbortOnDrop(AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// What woke Matrix's session.
pub enum Wake {
    Rooms,
    Members(String),
    Timeline,
    Picture(String, String, Option<Arc<Picture>>),
    QueueError(Result<SendQueueRoomError, broadcast::error::RecvError>),
    RetryQueue,
    Sync(State),
    /// A room's power levels changed.
    Powers(OwnedRoomId),
}

/// The signed-in Matrix account: sync, the room list, the open room and the
/// send queue. Matrix's session (`network`) owns it.
pub struct Matrix {
    session: Session,
    client: Client,
    trusted: bool,
    queue_errors: broadcast::Receiver<SendQueueRoomError>,
    queue_retry: Option<Instant>,
    /// Coalesced deadline for rebuilding [`room_index`] after room/space updates.
    rooms_refresh_at: Option<Instant>,
    // The SDK's room list stream borrows the client, so a task forwards it.
    rooms_changes: UnboundedReceiver<()>,
    _rooms_task: AbortOnDrop,
    room_info: Updates,
    space_changes: UnboundedReceiver<()>,
    member_changes: UnboundedReceiver<String>,
    space_handler: EventHandlerHandle,
    member_handler: EventHandlerHandle,
    media_sender: UnboundedSender<(String, String, Option<Arc<Picture>>)>,
    media: UnboundedReceiver<(String, String, Option<Arc<Picture>>)>,
    sync: Option<SessionSync>,
    sync_states: Pin<Box<dyn Stream<Item = State> + Send>>,
    open: Option<OpenRoom>,
    updates: Updates,
    online: bool,
    restart_sync: bool,
    stale_voice_checked: bool,
    powers: Powers,
    /// What the account looks like now, as last sent.
    view: Arc<AccountView>,
}

mod attachments;
mod command;
mod items;
mod lifecycle;
mod matrix_calls;
pub(crate) mod network;
mod power;
mod room;
mod sending;
#[cfg(test)]
mod tests;
mod timeline;

use attachments::*;
pub use items::item_key;
use items::*;
pub use matrix_calls::MatrixCalls;
pub use network::MatrixNetwork;
use power::*;
use room::*;
use sending::*;
use timeline::*;
