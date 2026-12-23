//! The Notifications page's choices.

use super::Prefs;

impl Prefs {
    pub fn set_notifications(&mut self, on: bool) {
        self.notifications = on;
        self.set_bool("notifications", on);
    }

    pub fn set_notification_text(&mut self, on: bool) {
        self.notification_text = on;
        self.set_bool("notification_text", on);
    }

    /// Whether a phone keeps the connection while Icebreak is in the
    /// background.
    pub fn set_background_connection(&mut self, on: bool) {
        self.background_connection = on;
        self.set_bool("background_connection", on);
    }
}
