//! What the member list will draw as the conversation on its way shows, so
//! its pictures can be there with it (docs/client/navigation.md).

use crate::{activity, members};
use icebreak_app_state::state::{Application, prelude::Navigation};
use icebreak_model::ids::split_room;

/// The addresses of the pictures the Activity cards and the first screen of
/// members draw.
pub fn pictures(app: &Application) -> Vec<String> {
    let state = &app.state;
    let Some(opening) = &state.opening else {
        return vec![];
    };
    let (members, rows) = opening.members();
    let mut pictures = vec![];
    if matches!(state.navigation, Navigation::Server(_)) {
        let server = |room: &str| split_room(room).map(|(server, _)| server.to_owned());
        let people = app
            .feed_asks
            .ahead
            .as_ref()
            .filter(|(room, _)| *room == opening.room)
            .or(state.activity_people.as_ref())
            .filter(|(room, _)| server(room) == server(&opening.room));
        if let Some((_, people)) = people {
            pictures.extend(activity::first_pictures(state, people, members));
        }
    }
    let fit = (app.view_height / members::HEIGHT).ceil() as usize;
    let on_screen = members.iter().enumerate().filter(|(at, _)| {
        let row = rows.map_or(Some(*at), |rows| rows.members.get(*at).copied());
        row.is_some_and(|row| row < fit)
    });
    let cosmetics = state.cosmetics;
    pictures.extend(
        on_screen
            .flat_map(|(_, member)| {
                members::urls(
                    member,
                    cosmetics.decorations,
                    !state.hide_nameplates,
                    cosmetics.server_tags,
                )
            })
            .map(str::to_owned),
    );
    pictures
}
