//! What a plugin is told of and asked about: events, notifications, decorations, identities.

use super::*;

impl PluginState {
    /// Drops every instance now, keeping the helper: for a moment the parent
    /// knows is idle, such as the window going to the tray.
    pub fn evict(&mut self) {
        self.bridge.evict();
    }

    /// Whether any plugin is enabled. The tap points test this first.
    pub fn enabled(&self) -> bool {
        self.bridge.enabled()
    }

    /// Activates what must run at startup: plugins whose manifest says
    /// `startup`, and any that intercept outgoing messages, since the first
    /// message must not go out before they are ready.
    pub fn start(&mut self) {
        self.bridge.start();
    }

    /// Hands one event to the plugins subscribed to it.
    ///
    /// The event is serialized once, only if someone subscribed, and its filter
    /// is applied here rather than in the helper.
    pub fn observe(&mut self, event: EventEnvelope) {
        self.bridge.observe(event);
    }

    /// Holds the activities about to be published for the plugins that
    /// rewrite them.
    pub fn activities(&mut self, activities: serde_json::Value) -> Option<u64> {
        self.bridge.activities(activities)
    }

    /// Holds the person's leaving the call in `room` while the plugins with
    /// `voice_pre_leave` answer; `None` when none is asked.
    pub fn voice_leaving(&mut self, room: &str) -> Option<u64> {
        self.bridge.voice_leaving(room)
    }

    /// Whether a plugin gates notifications.
    pub fn gates_notifications(&self) -> bool {
        self.bridge.gates_notifications()
    }

    /// Holds a notification for the plugins that gate them.
    pub fn notification(
        &mut self,
        pending: icebreak_plugin_api::hook::NotificationPending,
    ) -> Option<u64> {
        self.bridge.notification(pending)
    }

    /// Whether a plugin other than `from` gates toasts and plugin
    /// notifications.
    pub fn gates_toasts(&self, from: &PluginId) -> bool {
        self.bridge.gates_toasts(from)
    }

    /// Holds a plugin's notification for the plugins that gate toasts.
    pub fn toast(
        &mut self,
        pending: icebreak_plugin_api::hook::ToastPending,
        from: &PluginId,
    ) -> Option<u64> {
        self.bridge.toast(pending, from)
    }

    /// The same, for an event the person caused: each plugin told has the
    /// gesture.
    pub fn observe_gesture(&mut self, event: EventEnvelope) {
        self.bridge.observe_gesture(event);
    }

    /// Answers a call the application carried out, under the number the guest
    /// asked with.
    pub fn answer_call(&mut self, plugin: &PluginId, call: u64, answer: HostReturn) {
        self.bridge.answer_call(plugin, call, answer);
    }

    /// Whether an enabled plugin draws under messages, which a visible row
    /// checks before it costs anything.
    pub fn decorates(&self) -> bool {
        self.bridge.decorates()
    }

    /// Asks each of them what it draws under the rows on screen.
    pub fn decorate(&mut self, rows: &[icebreak_plugin_api::message::DecorateRequest]) {
        self.bridge.decorate(rows);
    }

    /// Whether an enabled plugin says how people look. A surface that shows a
    /// person asks this before it costs an answer.
    pub fn identifies(&self) -> bool {
        self.bridge.identifies()
    }

    /// How plugins say this person looks, when anything about them changed.
    ///
    /// It is one answer per (person, server) and not one per row: the cache is
    /// what makes a channel of twenty messages from one author cost one answer.
    pub fn identity(
        &mut self,
        person: &str,
        server: Option<&str>,
    ) -> Option<Arc<icebreak_plugin_api::identity::Identity>> {
        self.identities
            .get(person, server, std::time::Instant::now())
    }

    /// [`Self::identity`] for a surface that draws many people at once: it
    /// doesn't move them up the kept list, so it borrows nothing mutably.
    pub fn identity_of(
        &self,
        person: &str,
        server: Option<&str>,
    ) -> Option<Arc<icebreak_plugin_api::identity::Identity>> {
        self.identities
            .peek(person, server, std::time::Instant::now())
    }

    /// Asks the plugins about one person, when what is kept about them is
    /// missing or stale. A fresh answer costs nothing, which is what makes this
    /// safe to call from wherever a person is drawn.
    pub fn ask_identity(&mut self, request: icebreak_plugin_api::identity::IdentityRequest) {
        if !self.bridge.identifies() {
            return;
        }
        let pair = request.pair();
        if !self.identities.needs(
            &pair.0,
            Some(pair.1.as_str()).filter(|server| !server.is_empty()),
            std::time::Instant::now(),
        ) {
            return;
        }
        self.bridge.ask_identities(&[request]);
    }

    /// Keeps what a plugin answered about one person, and answers whether what
    /// a surface draws changed: the same answer again redraws nothing.
    pub fn note_identity(
        &mut self,
        person: &str,
        server: Option<&str>,
        rank: usize,
        identity: Option<icebreak_plugin_api::identity::Identity>,
    ) -> bool {
        self.identities
            .note(person, server, rank, identity, std::time::Instant::now())
    }

    /// Forgets every answer about how people look, which is what changing which
    /// plugins are enabled asks for: what a plugin that no longer runs said must
    /// not stay on screen. Answers whether anything was forgotten.
    pub fn forget_identities(&mut self) -> bool {
        self.identities.forget()
    }

    /// Forgets what plugins said about one person, so the next surface that
    /// shows them asks again.
    pub fn forget_identity(&mut self, person: &str) -> bool {
        self.identities.forget_person(person)
    }

    /// Asks again about one person, or everyone kept (`identity.refresh`),
    /// keeping what was said drawn until each new answer replaces it: a
    /// refresh never draws a name plain in between. True when anything was
    /// kept to ask about.
    pub fn refresh_identities(&mut self, person: Option<&str>) -> bool {
        match person {
            Some(person) => self.identities.refresh_person(person),
            None => self.identities.refresh(),
        }
    }

    /// What a recording answers its plugin through, once the plugin system
    /// runs.
    pub fn answerer(&mut self) -> Option<icebreak_plugins::bridge::Answerer> {
        self.bridge.answerer()
    }

    /// What paces plugins' overlays, once the plugin system runs.
    pub fn overlay_ticker(&mut self) -> Option<icebreak_plugins::bridge::OverlayTicker> {
        self.bridge.overlay_ticker()
    }

    /// Lets the rows on screen be asked for their decorations again now.
    pub fn decorate_again(&mut self) {
        self.bridge.decorate_again();
    }

    /// Lets the rows on screen ask one plugin again now, for one that said
    /// its decorations changed; the others keep their once-a-second window.
    pub fn decorate_again_for(&mut self, plugin: &PluginId) {
        self.bridge.decorate_again_for(plugin);
    }

    /// The count of answers that changed how somebody looks, so a redraw
    /// happens on a change and not on every answer.
    pub fn identity_changes(&self) -> u64 {
        self.identities.changes()
    }

    /// Whether an enabled plugin colours code blocks. A row reads its own
    /// markdown for fences only when one does.
    pub fn colours_code(&self) -> bool {
        self.bridge.colours_code()
    }

    /// Whether an enabled plugin keeps deleted messages visible, which is the
    /// only reason the timeline merges what the backend dropped.
    pub fn retains(&self) -> bool {
        self.bridge.retains()
    }

    /// Whether this block has been asked about, either way: a block whose
    /// answer is kept is never asked about again.
    pub fn knows_code_block(&self, block: &str) -> bool {
        self.code_blocks.knows(block)
    }

    /// The colours of one code block, or nothing: a block nobody coloured is
    /// drawn plain, the same as one nobody asked about.
    pub fn code_block(&self, block: &str) -> Option<Arc<Vec<icebreak_plugin_api::code::Span>>> {
        self.code_blocks.get(block)
    }
}
