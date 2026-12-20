//! State the window keeps between frames for `view/signin_matrix`.

use rune::TextEdit;

/// What the sign-in screen holds as it's filled in.
pub struct Fields {
    pub homeserver: TextEdit,
    pub username: TextEdit,
    pub password: TextEdit,
    /// A Matrix recovery key, in the verify banner.
    pub recovery: TextEdit,
    /// A saved session can be tried again.
    pub restore_available: bool,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            homeserver: TextEdit::new("https://matrix.org"),
            username: TextEdit::new(""),
            password: TextEdit::new("").secure(),
            recovery: TextEdit::new("").secure(),
            restore_available: false,
        }
    }
}
