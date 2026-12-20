//! keep-yapfast-file
//!
//! A signed release carries the product's name in its trusted comment, and an
//! install from before the rename checks for the old one. For those installs to
//! update at all, the first releases after the rename are signed with the old
//! comment (`scripts/sign-release` and the nightly workflow say which they
//! use), and this Icebreak accepts both. See `docs/legacy.md`; once nobody
//! updates from an old build, sign with the new comment only and delete this file.

/// The trusted comment of a release signed for installs from before the rename.
pub fn comment(tag: &str) -> String {
    format!("yapfast {tag} SHA256SUMS.txt")
}

#[cfg(test)]
mod tests {
    use crate::update::{
        Release, Version,
        signature::{KEYS, verify},
    };

    #[test]
    fn a_release_signed_with_the_old_comment_still_verifies() {
        let release = Release {
            version: Version::parse("v0.4.1").unwrap(),
            tag: "v0.4.1".into(),
            page: String::new(),
            notes: String::new(),
            assets: Vec::new(),
        };
        let sums = include_bytes!("testdata/sums.txt");
        let signed = include_str!("testdata/stable-legacy.minisig");
        assert_eq!(verify(&KEYS, sums, signed, &release), Ok(()));
        assert_eq!(super::comment("v0.4.1"), "yapfast v0.4.1 SHA256SUMS.txt");
    }
}
