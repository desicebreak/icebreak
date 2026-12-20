//! keep-yapfast-file
//!
//! What Yapfast, before the project was renamed Icebreak, called things that
//! an install carries over: the OS credential store's service name, where its
//! logins are, and the link scheme. See `docs/legacy.md`. To end the
//! compatibility, delete this module, `token/carried.rs`, and the calls to them.

/// The service name the logins were kept under in the OS credential store.
pub const KEYRING_SERVICE: &str = "io.github.yapfast.Yapfast";

/// The link scheme of Yapfast's own links, which still open here.
pub const SCHEME: &str = "yapfast";

/// `scheme` as this Icebreak names it: the old scheme is the new one.
pub fn own_scheme(scheme: &str) -> &str {
    if scheme == SCHEME { "icebreak" } else { scheme }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_old_scheme_is_the_new_one() {
        assert_eq!(super::own_scheme("yapfast"), "icebreak");
        assert_eq!(super::own_scheme("icebreak"), "icebreak");
        assert_eq!(super::own_scheme("discord"), "discord");
    }
}
