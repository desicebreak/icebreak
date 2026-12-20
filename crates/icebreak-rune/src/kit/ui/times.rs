//! State the window keeps between frames for `view/times`.

/// The day the message times were last worked out for, while a timeline
/// shows: the one timer to the next midnight is armed for it.
#[derive(Default)]
pub struct Day {
    pub armed: Option<chrono::NaiveDate>,
}

#[cfg(test)]
impl Day {
    pub fn armed(&self) -> Option<chrono::NaiveDate> {
        self.armed
    }

    pub fn set_armed(&mut self, day: Option<chrono::NaiveDate>) {
        self.armed = day;
    }
}
