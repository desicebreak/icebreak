//! keep-yapfast-file
//!
//! The old product name, which a plugin may not take (see `docs/legacy.md`).
//!
//! The rename script (`rename-to-icebreak`) leaves a file alone that carries
//! the marker in its first line, so the old names below stay as they are.

/// Whether a plugin's name, already lowercased and stripped of everything but
/// letters and digits, spells the old product name, which a plugin may not
/// take any more than the new one: people know it.
pub fn reserved(letters: &str) -> bool {
    letters.contains("yapfast")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_name_stays_reserved() {
        assert!(reserved("yapfastupdate"));
        assert!(!reserved("icebreak"));
    }
}
