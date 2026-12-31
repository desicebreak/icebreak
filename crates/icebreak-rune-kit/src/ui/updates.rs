//! State the window keeps between frames for `updates`.

/// Which build this is, as the root crate's `build_info` words it.
#[derive(Clone, Debug, Default)]
pub struct Build {
    /// Its number alone, as `0.5.1`.
    pub version: String,
    pub headline: String,
    /// Stable, Nightly, Pre-release or Development build.
    pub channel: &'static str,
    /// The commit and day.
    pub details: String,
    /// 0 a release, 1 a prerelease, 2 a development build.
    pub tone: i32,
    /// Everything on one line, which Copy version copies.
    pub summary: String,
}

/// What the window keeps of updates between frames.
#[derive(Default)]
pub struct UpdatesUi {
    /// The look under way tells of a newer release in a notification.
    pub announce: bool,
    /// When the next timed look is due, on Rune's clock.
    pub next_look: Option<f64>,
    /// Until when Copy version says Copied.
    pub copied_until: Option<f64>,
    pub build: Build,
}
