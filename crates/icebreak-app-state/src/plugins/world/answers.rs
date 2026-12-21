//! The answers a guest's reads get.

use super::*;

/// The application's state as the bridge reads it: what a guest's calls are
/// answered from, in the wire's own shapes. The methods above do the work; this
/// is the trait the bridge names, so that crate never sees `World`'s own fields.
impl icebreak_plugins::bridge::world::World for World {
    fn app(&self) -> icebreak_plugin_api::call::AppInfo {
        World::app(self)
    }

    fn me(&self) -> Option<icebreak_plugin_api::call::AccountView> {
        World::me(self)
    }

    fn selected(&self) -> Option<icebreak_plugin_api::event::RoomView> {
        World::selected(self)
    }

    fn room(&self, id: &str) -> Option<icebreak_plugin_api::event::RoomView> {
        World::room(self, id)
    }

    fn rooms(
        &self,
        limit: Option<usize>,
        allows: &dyn Fn(&str) -> bool,
    ) -> Vec<icebreak_plugin_api::event::RoomView> {
        World::rooms(self, limit, allows)
    }

    fn message(&self, room: &str, id: &str) -> Option<icebreak_plugin_api::event::MessageView> {
        World::message(self, room, id)
    }

    fn history(
        &self,
        room: &str,
        before: Option<&str>,
        limit: Option<usize>,
    ) -> Option<Vec<icebreak_plugin_api::event::MessageView>> {
        World::history(self, room, before, limit)
    }

    fn person(&self, id: &str) -> Option<icebreak_plugin_api::event::PersonView> {
        World::person(self, id)
    }

    fn member(&self, server: &str, id: &str) -> MemberAnswer {
        World::member(self, server, id)
    }

    fn members(&self) -> Option<Vec<MemberView>> {
        let held = self.read();
        let members = held.members.as_ref()?;
        Some(
            members
                .people
                .iter()
                .map(|member| MemberView {
                    person: person(member),
                    server: room_server(&members.room),
                    roles: member.roles.iter().cloned().collect(),
                    presence: member
                        .presence
                        .map(|around| crate::plugins::presence::name(around).to_owned()),
                    colour: member.color,
                    activity: member.activity.clone(),
                    timed_out_until: member.timed_out_until,
                })
                .collect(),
        )
    }

    fn voice(&self) -> Option<icebreak_plugin_api::call::VoiceView> {
        self.read().voice.clone()
    }
}
