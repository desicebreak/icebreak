//! What the taps share.

use super::*;
/// The Discord commands a plugin's call made, marked as the plugin's, so the
/// requests they make are counted against it (`icebreak_app_state::plugins::rates`).
/// Another network's command, or one for every network, goes as it was.
pub(super) fn for_plugin(plugin: &PluginId, effects: Vec<AppEffect>) -> Vec<AppEffect> {
    effects
        .into_iter()
        .map(|effect| match effect {
            AppEffect::Backend(command)
                if matches!(command.route(), icebreak_app_state::chat::Route::Discord) =>
            {
                AppEffect::Backend(Command::Discord(
                    icebreak_app_state::chat::DiscordCommand::ForPlugin {
                        plugin: plugin.to_string(),
                        command: Box::new(command),
                    },
                ))
            }
            effect => effect,
        })
        .collect()
}

/// Who came into a call (with their name) and who left it (with none), by
/// room, between two looks at who is in each.
pub fn voice_moves(
    before: &std::collections::HashMap<String, Vec<(String, String)>>,
    now: &std::collections::HashMap<String, Vec<(String, String)>>,
) -> Vec<(String, String, Option<String>)> {
    let rooms: std::collections::BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    let mut moves = Vec::new();
    for room in rooms {
        let was = before.get(room).map_or(&[][..], Vec::as_slice);
        let is = now.get(room).map_or(&[][..], Vec::as_slice);
        for (person, name) in is {
            if !was.iter().any(|(id, _)| id == person) {
                moves.push((room.clone(), person.clone(), Some(name.clone())));
            }
        }
        for (person, _) in was {
            if !is.iter().any(|(id, _)| id == person) {
                moves.push((room.clone(), person.clone(), None));
            }
        }
    }
    moves
}

/// The account as plugins name it: the Discord account's own id, as every
/// message, member and menu names people, or the Matrix account's.
pub fn plugin_account(state: &icebreak_app_state::AppState) -> Option<String> {
    state.discord_user.clone().or_else(|| {
        state
            .account
            .clone()
            .filter(|account| account != OLD_ACCOUNT)
    })
}

/// What a decorator is asked about one row: the author by the person id every
/// surface sends, with the name the row shows, and the text as the row shows
/// it and as Discord holds it.
pub fn decorate_request(
    room: &str,
    message: &icebreak_app_state::chat::ChatMessage,
    before: Option<&icebreak_app_state::chat::ChatMessage>,
) -> icebreak_plugin_api::message::DecorateRequest {
    // The row above, when it is a message of its own; a notice is nobody's.
    let before = before.filter(|before| before.notice.is_none());
    let bare = |message: &icebreak_app_state::chat::ChatMessage| -> String {
        icebreak_app_state::discord::sender_user(&message.sender)
            .unwrap_or(&message.sender)
            .to_owned()
    };
    icebreak_plugin_api::message::DecorateRequest {
        previous_message: before.map(|before| before.item.clone()).unwrap_or_default(),
        previous_author: before.map(bare).unwrap_or_default(),
        first_of_group: before
            .is_none_or(|before| !icebreak_app_state::chat::continues_group(before, message)),
        room: room.to_owned(),
        message: message.item.clone(),
        author: icebreak_app_state::discord::sender_user(&message.sender)
            .unwrap_or(&message.sender)
            .to_owned(),
        author_name: message.author.clone(),
        body: message.body.clone(),
        body_raw: icebreak_app_state::plugins::world::raw_body(message, room),
        own: message.own,
        pinned: message.pinned,
        stickers: icebreak_app_state::plugins::world::chat_stickers(message)
            .into_iter()
            .map(|sticker| sticker.id)
            .collect(),
    }
}
