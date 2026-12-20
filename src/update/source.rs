//! How this copy of Yapfast was put on the computer, which decides who
//! updates it: an AppImage and Windows' installer replace themselves, and a
//! package manager's copy is its manager's.

use yapfast_core::i18n::later;

/// How this copy of Yapfast was put on the computer, which decides who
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
            classify("/tmp/.mount_Yap/usr/bin/yapfast", true, false),
            Source::AppImage
        );
        assert_eq!(
            classify("/app/bin/yapfast", false, true).manager(),
            Some("Flatpak")
        );
        assert_eq!(
            manager(r"C:\Users\Ann\scoop\apps\yapfast\current\yapfast.exe"),
            Some("Scoop")
        );
        assert_eq!(
            manager(r"C:\ProgramData\chocolatey\lib\yapfast\yapfast.exe"),
            Some("Chocolatey")
        );
        assert_eq!(manager("/nix/store/abc-yapfast/bin/yapfast"), Some("Nix"));
        assert_eq!(
            manager("/home/linuxbrew/.linuxbrew/Cellar/yapfast/1/bin/yapfast"),
            Some("Homebrew")
        );
        assert_eq!(manager("/usr/bin/yapfast"), Some("your package manager"));
        assert_eq!(manager("/usr/local/bin/yapfast"), None);
        assert_eq!(
            classify(
                r"C:\Users\Ann\AppData\Local\Programs\Yapfast\yapfast.exe",
                false,
                false
            ),
            Source::Installer
        );
        assert_eq!(
            classify("/home/ann/src/yapfast/target/release/yapfast", false, false),
            Source::Other
        );
        assert_eq!(
            classify(r"X:\Dev\yapfast\target\release\yapfast.exe", false, false),
            Source::Other
        );
    }
}
