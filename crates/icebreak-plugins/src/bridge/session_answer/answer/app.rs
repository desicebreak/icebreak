use super::*;

impl Session {
    pub(super) fn answer_app(
        &self,
        shared: &Shared,
        call: HostCall,
        manifest: &icebreak_plugin_api::PluginManifest,
    ) -> HostReturn {
        match call.method.as_str() {
            call::method::APP_NOW => HostReturn::Ok(serde_json::json!(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis() as u64)
            )),
            call::method::APP_VERSION | call::method::APP_LOCALE | call::method::APP_THEME_MODE => {
                answered(shared.world.app())
            }
            call::method::ACCOUNT_ME => match shared.world.me() {
                Some(me) => answered(me),
                // Nobody is signed in, which is a thing a plugin can be told
                // rather than a failure: a build without a link has no account.
                None => HostReturn::Error {
                    message: "no account is signed in".to_owned(),
                },
            },
            call::method::ROOMS_SELECTED => answered_option(
                shared
                    .world
                    .selected()
                    .filter(|room| manifest.works_on(room.network.id())),
            ),
            call::method::ROOMS_GET => match parsed::<RoomGet>(&call) {
                Ok(request) => answered_option(
                    shared
                        .world
                        .room(&request.room)
                        .filter(|room| manifest.works_on(room.network.id())),
                ),
                Err(answer) => answer,
            },
            call::method::ROOMS_LIST => match parsed::<RoomsList>(&call) {
                Ok(request) => answered(
                    shared
                        .world
                        .rooms(request.limit, &|id| manifest.works_on(id)),
                ),
                Err(answer) => answer,
            },
            call::method::MESSAGES_GET => match parsed::<MessageGet>(&call) {
                Ok(request) => match shared.world.message(&request.room, &request.message) {
                    Some(message) => answered(message),
                    None => unknown_room(&request.room, "that message"),
                },
                Err(answer) => answer,
            },
            call::method::MESSAGES_HISTORY => match parsed::<MessageHistory>(&call) {
                Ok(request) if request.after.is_some() => HostReturn::Error {
                    message: if request.before.is_some() {
                        "`messages.history` takes `before` or `after`, not both".to_owned()
                    } else {
                        "`after` pages a Discord conversation's history".to_owned()
                    },
                },
                Ok(request) => {
                    match shared.world.history(
                        &request.room,
                        request.before.as_deref(),
                        request.limit,
                    ) {
                        Some(page) => answered(page),
                        None => unknown_room(&request.room, "its history"),
                    }
                }
                Err(answer) => answer,
            },
            call::method::PEOPLE_GET => match parsed::<PeopleGet>(&call) {
                Ok(request) => answered_option(shared.world.person(&request.person)),
                Err(answer) => answer,
            },
            call::method::PEOPLE_MEMBERS => match shared.world.members() {
                Some(members) => answered(members),
                None => HostReturn::Error {
                    message: "no member list is open: `people.members` reads the open \
                              conversation's"
                        .to_owned(),
                },
            },
            call::method::PEOPLE_MEMBER => match parsed::<PeopleMember>(&call) {
                Ok(request) => match shared.world.member(&request.server, &request.person) {
                    crate::bridge::world::MemberAnswer::Open(found) => answered_option(found),
                    crate::bridge::world::MemberAnswer::NotOpen => HostReturn::Error {
                        message: format!(
                            "the members of {} aren't open: `people.member` answers for the \
                             conversation on screen",
                            request.server
                        ),
                    },
                },
                Err(answer) => answer,
            },
            _ => HostReturn::Unsupported,
        }
    }
}
