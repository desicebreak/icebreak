//! What an activity's button addresses hold.
//! (the behaviour is in the account area; this file holds the types)

/// How many activities' Rich Presence button addresses are kept, one a
/// person: those of the cards looked at lately. Discord's client sets no
/// such bound; this is Icebreak's own.
pub const ACTIVITY_LINKS: usize = 16;

/// The addresses Discord gave for people's Rich Presence buttons, one
/// activity a person, the newest last and at most [`ACTIVITY_LINKS`], so a
/// second click asks no more. Discord's client keeps them by person
/// (`getActivityMetadata(userId)`) and forgets them on every change of that
/// person's presence; here each is kept with its activity's session and
/// application, and one of another activity is asked again. They go when
/// the account does.
#[derive(Default)]
pub struct ActivityLinks(pub std::collections::VecDeque<Kept>);

/// One person's activity's button addresses.
pub struct Kept {
    pub user: String,
    pub session: String,
    /// Its application's id, `0` without one, as Discord's client asks.
    pub application: String,
    pub links: Links,
}

pub enum Links {
    /// Discord is asked; its answer opens this button's.
    Asked(usize),
    /// Each button's address, in their order.
    Came(Vec<Option<String>>),
}
