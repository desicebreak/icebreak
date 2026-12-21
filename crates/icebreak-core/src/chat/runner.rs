//! The chat actor: starts the networks and voice, and routes the UI's commands
//! to the one a command is for.
use crate::voice::Controller;
use icebreak_media::voice_devices::DEVICES;
use icebreak_protocol::backend::CallRegistry;
use std::path::PathBuf;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

#[cfg(feature = "discord")]
use icebreak_model::network::Network;

use icebreak_protocol::{backend::Which, chat::*};

/// Whether Icebreak can start without the sign-in screen: with a saved Matrix
/// session, or always in a build without Matrix, where Discord uses the
/// account linked on this device.
pub fn can_restore(root: &std::path::Path) -> bool {
    #[cfg(feature = "matrix")]
    return root.join("active.toml").exists();
    #[cfg(all(not(feature = "matrix"), feature = "discord"))]
    return {
        let _ = root;
        icebreak_discord_api::token::load().is_ok()
    };
    #[cfg(not(any(feature = "matrix", feature = "discord")))]
    {
        let _ = root;
        true
    }
}

/// What woke the actor. Each network's own events are handled by its module.
#[allow(
    clippy::large_enum_variant,
    reason = "one lives at a time, on the actor's stack, so boxing would only add allocations"
)]
enum Wake {
    Command(Option<Command>),
    Voice(bool),
    #[cfg(feature = "matrix")]
    Matrix(icebreak_matrix::chat::Wake),
    #[cfg(feature = "discord")]
    Discord(icebreak_discord_text::discord_text::Wake),
}

pub async fn run(
    root: PathBuf,
    which: Which,
    mut commands: UnboundedReceiver<Command>,
    events: UnboundedSender<Event>,
) {
    let remembered = root.join(DEVICES);
    #[cfg(feature = "matrix")]
    let session = match icebreak_matrix::chat::open(root, which).await {
        Ok(session) => session,
        Err(error) => {
            let _ = events.send(Event::Error(error.to_string()));
            return;
        }
    };
    // Discord connects when this device has a linked account; see docs/discord/README.md.
    // Why a linked account isn't running answers the commands that need it.
    #[cfg(feature = "discord")]
    let (mut discord, mut discord_error) = match icebreak_discord_text::discord_text::Chat::start()
    {
        Ok(discord) => (discord, None),
        Err(error) => (None, Some(discord_failed(&error))),
    };
    // Whether the Discord account lists the channels hidden from it, as
    // the app's preference says.
    #[cfg(feature = "discord")]
    let mut show_hidden = false;
    // Voice joins the accounts' calls through this, so linking and
    // unlinking reach it too.
    let calls = CallRegistry::default();
    #[cfg(feature = "discord")]
    let mut linked = Linked {
        calls: calls.clone(),
        offered: None,
    };
    #[cfg(feature = "discord")]
    linked.send_replace(
        discord
            .as_ref()
            .map(icebreak_discord_text::discord_text::Chat::service),
    );
    #[cfg(not(feature = "matrix"))]
    {
        let refused = match which {
            Which::SignIn(_) => Some("This build of Icebreak has no Matrix sign-in."),
            #[cfg(feature = "discord")]
            Which::Saved if discord.is_none() => Some(
                discord_error
                    .as_deref()
                    .unwrap_or("Link your Discord account to sign in."),
            ),
            #[cfg(not(feature = "discord"))]
            Which::Saved => Some("This build of Icebreak has no networks."),
            #[allow(
                unreachable_patterns,
                reason = "reached in builds without one of the networks"
            )]
            _ => None,
        };
        if let Some(refused) = refused {
            let _ = events.send(Event::Error(refused.into()));
            return;
        }
    }
    let Ok(mut voice) = Controller::start_remembering(calls.clone(), Some(remembered)) else {
        let _ = events.send(Event::Error(
            "Could not start the voice worker. Restart Icebreak and retry.".into(),
        ));
        return;
    };
    #[cfg(feature = "matrix")]
    let mut matrix_voice =
        icebreak_matrix::chat::MatrixVoice::new(voice.handle(), calls.clone(), session.lease());
    #[cfg(feature = "matrix")]
    let mut matrix = icebreak_matrix::chat::Matrix::connect(session, &events).await;
    #[cfg(feature = "discord")]
    if let Some(error) = &discord_error {
        let _ = events.send(Event::Error(error.clone()));
    }
    #[cfg(feature = "discord")]
    send_discord_accounts(&events);
    #[cfg(not(feature = "matrix"))]
    let _ = events.send(Event::Account(AccountEvent::Connected {
        user: "Discord".into(),
        trusted: true,
        storage: icebreak_discord_text::discord_link::login_storage(),
    }));

    // The actor waits on network events rather than polling the account or the UI.
    loop {
        #[cfg(feature = "matrix")]
        matrix.restart_sync(&events).await;
        let wake = {
            // Each network's wait is cancel safe, and handling happens outside it.
            #[cfg(feature = "matrix")]
            let matrix_wake = async { Wake::Matrix(matrix.wait().await) };
            #[cfg(not(feature = "matrix"))]
            let matrix_wake = std::future::pending::<Wake>();
            #[cfg(feature = "discord")]
            let discord_wake = async {
                match discord.as_mut() {
                    Some(discord) => Wake::Discord(discord.wait().await),
                    None => std::future::pending().await,
                }
            };
            #[cfg(not(feature = "discord"))]
            let discord_wake = std::future::pending::<Wake>();
            tokio::select! {
                command = commands.recv() => Wake::Command(command),
                changed = voice.states.changed(), if voice.states.has_changed().is_ok() => Wake::Voice(changed.is_ok()),
                wake = matrix_wake => wake,
                wake = discord_wake => wake,
            }
        };
        match wake {
            Wake::Command(None) => break,
            Wake::Command(Some(command)) => match command.route() {
                Route::Voice => {
                    if let Command::Voice(command) = command {
                        voice.command(command);
                    }
                }
                Route::Every => {
                    #[cfg(feature = "discord")]
                    if let Some(discord) = discord.as_mut() {
                        discord.command(command.clone(), &events);
                    }
                    #[cfg(feature = "matrix")]
                    if !matrix.command(command, &mut matrix_voice, &events).await {
                        break;
                    }
                }
                #[cfg(feature = "discord")]
                Route::Discord => match command {
                    // The preference outlives the account: the next one connected
                    // lists by it too.
                    Command::Account(AccountCommand::ShowHiddenChannels(show)) => {
                        show_hidden = show;
                        if let Some(discord) = discord.as_mut() {
                            discord.command(command, &events);
                        }
                    }
                    Command::Account(AccountCommand::Start) => {
                        // Linking saved the login and made it the active one.
                        let replacing = discord.is_some();
                        connect_discord(
                            &mut discord,
                            &mut discord_error,
                            &mut linked,
                            &voice,
                            &events,
                            show_hidden,
                        );
                        if replacing {
                            let _ = events.send(Event::Account(AccountEvent::Switched));
                        }
                        send_discord_accounts(&events);
                    }
                    Command::Account(AccountCommand::SwitchAccount(id)) => {
                        match icebreak_discord_api::token::switch(&id) {
                            Ok(()) => {
                                connect_discord(
                                    &mut discord,
                                    &mut discord_error,
                                    &mut linked,
                                    &voice,
                                    &events,
                                    show_hidden,
                                );
                                let _ = events.send(Event::Account(AccountEvent::Switched));
                            }
                            Err(error) => {
                                tracing::warn!(%error, "could not switch the Discord account");
                                let _ = events.send(Event::Error(
                                    "Could not switch to that Discord account.".into(),
                                ));
                            }
                        }
                        send_discord_accounts(&events);
                    }
                    Command::Account(AccountCommand::RemoveAccount(id)) => {
                        let active = icebreak_discord_api::token::listing()
                            .ok()
                            .and_then(|listing| listing.active);
                        if active.as_deref() == Some(id.as_str()) {
                            // Its session ends, if Icebreak's QR login made it, and
                            // the next account, if any, takes its place.
                            let kept = stop_discord(&mut discord, &mut linked, &voice, true);
                            let remaining = icebreak_discord_api::token::forget_account(&id);
                            match remaining {
                                Ok(Some(_)) => {
                                    connect_discord(
                                        &mut discord,
                                        &mut discord_error,
                                        &mut linked,
                                        &voice,
                                        &events,
                                        show_hidden,
                                    );
                                    let _ = events.send(Event::Account(AccountEvent::Switched));
                                }
                                Ok(None) => {
                                    discord_error = None;
                                    let _ = events.send(Event::Account(AccountEvent::Unlinked));
                                    if kept {
                                        let _ =
                                            events.send(Event::Account(AccountEvent::SessionKept));
                                    }
                                }
                                Err(error) => {
                                    tracing::warn!(%error, "could not forget the Discord login");
                                    let _ = events.send(Event::Error(
                                        "Could not log out of that Discord account.".into(),
                                    ));
                                }
                            }
                        } else {
                            end_other_session(&id);
                            if let Err(error) = icebreak_discord_api::token::forget_account(&id) {
                                tracing::warn!(%error, "could not forget the Discord login");
                                let _ = events.send(Event::Error(
                                    "Could not log out of that Discord account.".into(),
                                ));
                            }
                        }
                        send_discord_accounts(&events);
                    }
                    Command::Account(AccountCommand::Unlink) => {
                        let kept = unlink_discord(&mut discord, &mut linked, &voice);
                        discord_error = None;
                        let _ = events.send(Event::Account(AccountEvent::Unlinked));
                        if kept {
                            let _ = events.send(Event::Account(AccountEvent::SessionKept));
                        }
                        send_discord_accounts(&events);
                    }
                    command => match discord.as_mut() {
                        Some(discord) => discord.command(command, &events),
                        None => icebreak_discord_text::discord_text::without(
                            command,
                            discord_error
                                .as_deref()
                                .unwrap_or(icebreak_discord_text::discord_text::NOT_LINKED),
                            &events,
                        ),
                    },
                },
                #[cfg(feature = "matrix")]
                Route::Matrix => {
                    if !matrix.command(command, &mut matrix_voice, &events).await {
                        break;
                    }
                }
                #[cfg(not(feature = "matrix"))]
                Route::Matrix => {
                    if let Command::Account(AccountCommand::Logout) = command {
                        // Only the active account logs out; another one, if
                        // linked, takes its place.
                        #[cfg(feature = "discord")]
                        let mut kept = false;
                        #[cfg(feature = "discord")]
                        {
                            let active = icebreak_discord_api::token::listing()
                                .ok()
                                .and_then(|listing| listing.active);
                            if let Some(active) = active {
                                kept = stop_discord(&mut discord, &mut linked, &voice, true);
                                if matches!(
                                    icebreak_discord_api::token::forget_account(&active),
                                    Ok(Some(_))
                                ) {
                                    connect_discord(
                                        &mut discord,
                                        &mut discord_error,
                                        &mut linked,
                                        &voice,
                                        &events,
                                        show_hidden,
                                    );
                                    let _ = events.send(Event::Account(AccountEvent::Switched));
                                    send_discord_accounts(&events);
                                    continue;
                                }
                            }
                        }
                        let _ = events.send(Event::Account(AccountEvent::LoggedOut));
                        // After the reset, for the sign-in screen to say.
                        #[cfg(feature = "discord")]
                        if kept {
                            let _ = events.send(Event::Account(AccountEvent::SessionKept));
                        }
                        break;
                    }
                }
                // This build has no Discord to carry it out.
                #[cfg(not(feature = "discord"))]
                Route::Discord => {}
            },
            Wake::Voice(changed) => {
                if changed {
                    let _ = events.send(Event::Voice(voice.states.borrow_and_update().clone()));
                }
            }
            #[cfg(feature = "matrix")]
            Wake::Matrix(wake) => matrix.handle(wake, &matrix_voice, &events).await,
            #[cfg(feature = "discord")]
            Wake::Discord(wake) => {
                if let Some(discord) = discord.as_mut() {
                    discord.handle(wake, &events);
                }
            }
        }
    }
    #[cfg(feature = "matrix")]
    drop(matrix_voice);
    voice.stop().await;
    #[cfg(feature = "matrix")]
    matrix.stop().await;
}

/// The linked Discord account's calls, as the voice thread is offered them.
#[cfg(feature = "discord")]
struct Linked {
    calls: CallRegistry,
    offered: Option<std::sync::Arc<dyn icebreak_protocol::backend::CallProvider>>,
}

#[cfg(feature = "discord")]
impl Linked {
    /// Offers the calls of the account `discord` connects, in place of
    /// those offered before.
    fn send_replace(&mut self, discord: Option<icebreak_discord_api::service::Discord>) {
        if let Some(offered) = self.offered.take() {
            self.calls.remove(&offered);
        }
        if let Some(discord) = discord {
            let offered: std::sync::Arc<dyn icebreak_protocol::backend::CallProvider> =
                std::sync::Arc::new(icebreak_discord_text::network::DiscordCalls(discord));
            self.calls.add(offered.clone());
            self.offered = Some(offered);
        }
    }
}

/// Logs why Discord couldn't start, and says so as the person sees it.
#[cfg(feature = "discord")]
fn discord_failed(error: &anyhow::Error) -> String {
    tracing::warn!(error = format!("{error:#}"), "could not start Discord");
    format!("Discord couldn't start: {error}")
}

/// Connects the active Discord account in place of the one running, which
/// is stopped first so that what it kept goes to disk before the next one
/// takes its files. Why it couldn't connect answers the commands that need it.
#[cfg(feature = "discord")]
fn connect_discord(
    discord: &mut Option<icebreak_discord_text::discord_text::Chat>,
    discord_error: &mut Option<String>,
    linked: &mut Linked,
    voice: &Controller,
    events: &UnboundedSender<Event>,
    show_hidden: bool,
) {
    stop_discord(discord, linked, voice, false);
    let started = icebreak_discord_text::discord_text::Chat::start()
        .and_then(|started| started.ok_or_else(|| anyhow::anyhow!("its login wasn't saved")));
    match started {
        Ok(started) => {
            let mut started = started;
            started.command(
                Command::Account(AccountCommand::ShowHiddenChannels(show_hidden)),
                events,
            );
            *discord = Some(started);
            *discord_error = None;
        }
        Err(error) => {
            let error = discord_failed(&error);
            let _ = events.send(Event::Error(error.clone()));
            *discord_error = Some(error);
        }
    }
    linked.send_replace(
        discord
            .as_ref()
            .map(icebreak_discord_text::discord_text::Chat::service),
    );
}

/// Says which Discord accounts are linked, and which is active.
#[cfg(feature = "discord")]
fn send_discord_accounts(events: &UnboundedSender<Event>) {
    let listing = match icebreak_discord_api::token::listing() {
        Ok(listing) => listing,
        Err(error) => {
            tracing::warn!(%error, "could not list the Discord accounts");
            return;
        }
    };
    let accounts = listing
        .accounts
        .into_iter()
        .map(|account| DiscordAccount {
            avatar: Some(account.avatar).filter(|avatar| !avatar.is_empty()),
            id: account.id,
            name: if account.name.is_empty() {
                account.username.clone()
            } else {
                account.name
            },
            username: account.username,
        })
        .collect();
    let _ = events.send(Event::Account(AccountEvent::Accounts {
        accounts,
        active: listing.active.unwrap_or_default(),
    }));
}

/// Stops the running Discord account, the active one: leaves its call and,
/// with `log_out`, ends its session on Discord if Icebreak's QR login made
/// it. A pasted token's session is the app or browser it came from, which
/// stays signed in; says whether it was one. Called before the account is
/// forgotten, which takes how it was linked.
#[cfg(feature = "discord")]
fn stop_discord(
    discord: &mut Option<icebreak_discord_text::discord_text::Chat>,
    linked: &mut Linked,
    voice: &Controller,
    log_out: bool,
) -> bool {
    if voice
        .states
        .borrow()
        .room
        .as_deref()
        .is_some_and(|room| Network::of(room) == Network::Discord)
    {
        voice.command(icebreak_model::voice::Command::Leave);
    }
    linked.send_replace(None);
    let Some(chat) = discord.take() else {
        return false;
    };
    if !log_out {
        return false;
    }
    let origin = icebreak_discord_api::token::origin();
    let service = chat.service();
    tokio::spawn(async move {
        if let Err(error) = service.sign_out(origin).await {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not end the Discord session"
            );
        }
    });
    !origin.ends_session()
}

/// Ends the session on Discord of a linked account that isn't running, if
/// Icebreak's QR login made it; a pasted token's stays, as the running one's
/// does.
#[cfg(feature = "discord")]
fn end_other_session(id: &str) {
    if !icebreak_discord_api::token::origin_of(id).ends_session() {
        return;
    }
    let Ok(token) = icebreak_discord_api::token::token_of(id) else {
        return;
    };
    tokio::spawn(async move {
        let ended = match icebreak_discord_api::api::Api::new(token) {
            Ok(api) => api.logout().await,
            Err(error) => Err(error),
        };
        if let Err(error) = ended {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not end the Discord session"
            );
        }
    });
}

/// Forgets every linked Discord account on this device: leaves the call,
/// ends the running session on Discord if Icebreak's QR login made it, and
/// stops it; says whether that session stays, as [`stop_discord`] does.
#[cfg(feature = "discord")]
fn unlink_discord(
    discord: &mut Option<icebreak_discord_text::discord_text::Chat>,
    linked: &mut Linked,
    voice: &Controller,
) -> bool {
    let kept = stop_discord(discord, linked, voice, true);
    if let Err(error) = icebreak_discord_api::token::forget() {
        tracing::warn!(%error, "could not forget the Discord login");
    }
    kept
}
