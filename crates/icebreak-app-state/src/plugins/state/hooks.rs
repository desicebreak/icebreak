//! Code blocks, scopes and the hooks on sending, members and presence.

use super::*;

impl PluginState {
    /// Asks the plugins about these code blocks, which the caller takes from the
    /// fences of the messages on screen.
    pub fn ask_code_blocks(
        &mut self,
        blocks: &[icebreak_plugin_api::code::CodeBlockRequest],
        room: &str,
    ) {
        if !self.bridge.colours_code() || blocks.is_empty() {
            return;
        }
        self.bridge.ask_code_blocks(blocks, room);
    }

    /// Where a plugin runs (`icebreak_plugins_store::scopes`).
    pub fn scope(&self, plugin: &PluginId) -> icebreak_plugins_store::scopes::Scope {
        self.bridge.scope(plugin)
    }

    /// Changes where a plugin runs, kept in `scopes.json`; true when it
    /// changed. An error is a change that applies and couldn't be written down.
    pub fn set_scope(
        &mut self,
        plugin: &PluginId,
        scope: icebreak_plugins_store::scopes::Scope,
    ) -> anyhow::Result<bool> {
        self.bridge.set_scope(plugin, scope)
    }

    /// Whether a plugin runs in `place`.
    pub fn runs_in(
        &self,
        plugin: &PluginId,
        place: &icebreak_plugins_store::scopes::Place,
    ) -> bool {
        self.bridge.runs_in(plugin, place)
    }

    /// The plugins turned off in `place`.
    pub fn off_in(&self, place: &icebreak_plugins_store::scopes::Place) -> Vec<PluginId> {
        self.bridge.off_in(place)
    }

    /// Counts one Discord request made for a plugin, and answers the warning
    /// to show, if this one is worth one.
    pub fn note_rate(
        &self,
        plugin: &PluginId,
        note: &icebreak_plugins_store::rates::Note,
    ) -> Option<icebreak_plugins_store::rates::Warning> {
        self.bridge.note_rate(plugin, note)
    }

    /// A number that moves whenever where any plugin runs does.
    pub fn scope_changes(&self) -> u64 {
        self.bridge.scope_changes()
    }

    /// Keeps what a plugin made of one code block, and answers whether what a
    /// surface draws changed.
    pub fn note_code_block(
        &mut self,
        block: &str,
        rank: usize,
        spans: Option<Vec<icebreak_plugin_api::code::Span>>,
    ) -> bool {
        self.code_blocks.note(block, rank, spans)
    }

    /// Forgets every code block's colours, which is what changing which plugins
    /// are enabled asks for. Answers whether anything was forgotten.
    pub fn forget_code_blocks(&mut self) -> bool {
        self.code_blocks.forget()
    }

    /// The count of answers that changed how a block draws, so the interface
    /// redraws a block that was coloured and not every block asked about.
    pub fn code_block_changes(&self) -> u64 {
        self.code_blocks.changes()
    }

    /// The people in this member list whose presence moved, which is what a
    /// `presence` subscriber is told. The first list of a conversation reports
    /// nobody: a plugin can read who is there with `people.member`.
    ///
    /// It costs one comparison per member and nothing else, so a member list
    /// that arrives again with the same presences makes no event at all.
    pub fn presence_changes(
        &mut self,
        people: &[icebreak_model::chat::ChatMember],
    ) -> Vec<(String, &'static str)> {
        let first = self.presences.empty();
        self.presences.changes(people, first)
    }

    /// Who appeared in and who left the open room's member list since its last
    /// list: one comparison per member.
    pub fn roster_changes(
        &mut self,
        room: &str,
        people: &[icebreak_model::chat::ChatMember],
    ) -> (Vec<(String, String)>, Vec<String>) {
        self.roster.changes(room, people)
    }

    /// Forgets every presence said, for when the people it was about are no
    /// longer the ones on screen.
    pub fn forget_presences(&mut self) {
        self.presences.forget();
        self.roster.forget();
    }

    /// Whether an enabled plugin badges people in the member list, which a list
    /// that scrolls checks before it costs anything.
    pub fn decorates_members(&self) -> bool {
        self.bridge.decorates_members()
    }

    /// How many plugins badge people in the member list.
    pub fn member_decorator_count(&self) -> usize {
        self.bridge.member_decorator_count()
    }

    /// Asks each of them for the badge of a person the member list shows.
    pub fn decorate_members(
        &mut self,
        rows: &[icebreak_plugin_api::message::DecorateMemberRequest],
    ) {
        self.bridge.decorate_members(rows);
    }

    /// Runs the `message.pre_send` chain, if anything intercepts sends.
    pub fn pre_send(&mut self, draft: Draft) -> PreSend {
        self.bridge.pre_send(draft)
    }

    /// Runs the chain in front of an edit, which is its own set of plugins.
    pub fn pre_edit(&mut self, draft: Draft) -> PreSend {
        self.bridge.pre_edit(draft)
    }

    /// Runs the chain in front of a typing indicator, and answers the id it is
    /// held under when a plugin may withhold it.
    pub fn typing(&mut self, room: &str) -> Option<u64> {
        self.bridge.typing(room)
    }

    /// Runs the chain in front of an upload, and answers the id it is held
    /// under when a plugin may rename, withhold, read or replace it: the file
    /// is at `path`, and a replacement is held to `limit`, the room's.
    pub fn attachment(
        &mut self,
        pending: AttachmentPending,
        path: &Path,
        limit: u64,
    ) -> Option<u64> {
        self.bridge.attachment(pending, path, limit)
    }
}
