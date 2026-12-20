//! keep-yapfast-file
//!
//! The `YAPFAST_` environment variables, read as the `ICEBREAK_` ones.
//!
//! A person who set `YAPFAST_LOG` in a shell profile, a service or a launcher
//! still gets it. Each `YAPFAST_NAME` that is set, with no `ICEBREAK_NAME`
//! beside it, is copied to `ICEBREAK_NAME` once at start-up, so the rest of
//! Icebreak reads only the new names. The new name wins when both are set.

use std::ffi::OsString;

const OLD: &str = "YAPFAST_";
const NEW: &str = "ICEBREAK_";

/// Copies each old variable that has no new one to the new name.
///
/// # Safety
///
/// Changes the environment, so no other thread may be running: call it first
/// in `main`, as `fix_mmap_threshold` is.
pub unsafe fn adopt_environment() {
    for (name, value) in carried(std::env::vars_os(), |name| std::env::var_os(name).is_some()) {
        // SAFETY: the caller promises nothing else runs yet.
        unsafe { std::env::set_var(name, value) };
    }
}

/// The new variables to set: those named by an old one that is set, unless
/// `has` says the new one is.
fn carried(
    vars: impl Iterator<Item = (OsString, OsString)>,
    has: impl Fn(&str) -> bool,
) -> Vec<(String, OsString)> {
    vars.filter_map(|(name, value)| {
        let rest = name.to_str()?.strip_prefix(OLD)?;
        let new = format!("{NEW}{rest}");
        (!rest.is_empty() && !has(&new)).then_some((new, value))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(list: &[(&str, &str)]) -> impl Iterator<Item = (OsString, OsString)> {
        list.iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn an_old_variable_is_carried_to_the_new_name() {
        let list = [
            ("YAPFAST_LOG", "debug"),
            ("PATH", "/bin"),
            ("YAPFAST_", "x"),
        ];
        let set = carried(vars(&list), |_| false);
        assert_eq!(set, [("ICEBREAK_LOG".to_owned(), OsString::from("debug"))]);
    }

    #[test]
    fn a_new_variable_wins() {
        let list = [("YAPFAST_LOG", "debug"), ("ICEBREAK_LOG", "warn")];
        let set = carried(vars(&list), |name| name == "ICEBREAK_LOG");
        assert!(set.is_empty());
    }
}
