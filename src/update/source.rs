//! How this copy of Icebreak was put on the computer, which decides who
//! updates it: an AppImage and Windows' installer replace themselves, and a
//! package manager's copy is its manager's.

use icebreak_core::i18n::later;

/// How this copy of Icebreak was put on the computer, which decides who
/// updates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A Linux AppImage, which replaces itself with a newer file.
    AppImage,
    /// Windows' installer, whose newer installer replaces the program.
    Installer,
    /// A package manager owns the files, and updates them: its name.
    Manager(&'static str),
    /// A folder the person unpacked, or a build of their own.
    Other,
}

impl Source {
    /// The package manager that updates this copy, if one does.
    pub fn manager(self) -> Option<&'static str> {
        match self {
            Source::Manager(name) => Some(name),
            _ => None,
        }
    }
}

/// Where the running program came from: `exe` is its path, `appimage` the
/// `APPIMAGE` environment variable and `flatpak` whether `FLATPAK_ID` is set.
/// Paths are matched in lower case with `/` for `\`, so one list serves both
/// systems.
pub fn classify(exe: &str, appimage: bool, flatpak: bool) -> Source {
    if appimage {
        return Source::AppImage;
    }
    if flatpak {
        return Source::Manager("Flatpak");
    }
    let path = exe.replace('\\', "/").to_lowercase();
    let inside = |folder: &str| path.contains(folder);
    const MANAGERS: [(&str, &str); 9] = [
        ("/scoop/", "Scoop"),
        ("/chocolatey/", "Chocolatey"),
        ("/winget/packages/", "WinGet"),
        ("/windowsapps/", later("the Microsoft Store")),
        ("/nix/store/", "Nix"),
        ("/snap/", "Snap"),
        ("/homebrew/", "Homebrew"),
        ("/cellar/", "Homebrew"),
        ("/linuxbrew/", "Homebrew"),
    ];
    if let Some((_, name)) = MANAGERS.iter().find(|(folder, _)| inside(folder)) {
        return Source::Manager(name);
    }
    // Distribution packages install under /usr, which a person doesn't
    // unpack into.
    if path.starts_with("/usr/") && !path.starts_with("/usr/local/") {
        return Source::Manager(later("your package manager"));
    }
    if inside("/appdata/local/programs/") || inside("/program files") {
        return Source::Installer;
    }
    Source::Other
}

/// [`classify`] for the running program.
pub fn source() -> Source {
    let exe = std::env::current_exe().unwrap_or_default();
    classify(
        &exe.to_string_lossy(),
        std::env::var_os("APPIMAGE").is_some(),
        std::env::var_os("FLATPAK_ID").is_some(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_decides_who_updates() {
        let manager = |exe| classify(exe, false, false).manager();
        assert_eq!(
            classify("/tmp/.mount_Yap/usr/bin/icebreak", true, false),
            Source::AppImage
        );
        assert_eq!(
            classify("/app/bin/icebreak", false, true).manager(),
            Some("Flatpak")
        );
        assert_eq!(
            manager(r"C:\Users\Ann\scoop\apps\icebreak\current\icebreak.exe"),
            Some("Scoop")
        );
        assert_eq!(
            manager(r"C:\ProgramData\chocolatey\lib\icebreak\icebreak.exe"),
            Some("Chocolatey")
        );
        assert_eq!(manager("/nix/store/abc-icebreak/bin/icebreak"), Some("Nix"));
        assert_eq!(
            manager("/home/linuxbrew/.linuxbrew/Cellar/icebreak/1/bin/icebreak"),
            Some("Homebrew")
        );
        assert_eq!(manager("/usr/bin/icebreak"), Some("your package manager"));
        assert_eq!(manager("/usr/local/bin/icebreak"), None);
        assert_eq!(
            classify(
                r"C:\Users\Ann\AppData\Local\Programs\Icebreak\icebreak.exe",
                false,
                false
            ),
            Source::Installer
        );
        assert_eq!(
            classify(
                "/home/ann/src/icebreak/target/release/icebreak",
                false,
                false
            ),
            Source::Other
        );
        assert_eq!(
            classify(r"X:\Dev\icebreak\target\release\icebreak.exe", false, false),
            Source::Other
        );
    }
}
