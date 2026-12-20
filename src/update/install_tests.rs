use super::*;
use crate::update::Version;
use icebreak_protocol::runtime::BackgroundRuntime;

#[test]
fn aborting_an_update_cleans_only_its_own_staging_file() {
    let folder = tempfile::tempdir().unwrap();
    let target = Target::AppImage {
        asset: asset("Icebreak.AppImage"),
        current: folder.path().join("current.AppImage"),
    };
    let first = target.staging().unwrap();
    let retry = target.staging().unwrap();
    let cancelled_path = first.to_path_buf();
    assert_ne!(&*first, &*retry);
    drop(first);
    assert!(!cancelled_path.exists());
    assert!(retry.exists());
}

#[test]
fn a_new_update_removes_only_files_left_long_ago() {
    let folder = tempfile::tempdir().unwrap();
    let target = Target::AppImage {
        asset: asset("Icebreak.AppImage"),
        current: folder.path().join("current.AppImage"),
    };
    let left = folder.path().join(format!("{STAGING_PREFIX}crashed.part"));
    let going = folder.path().join(format!("{STAGING_PREFIX}going.part"));
    let other = folder.path().join("notes.part");
    for path in [&left, &going, &other] {
        std::fs::write(path, b"x").unwrap();
    }
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
    for path in [&left, &other] {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }
    let _new = target.staging().unwrap();
    assert!(!left.exists());
    assert!(going.exists());
    assert!(other.exists());
}

#[test]
fn a_cancelled_update_cannot_begin_installing() {
    let progress = Progress::default();
    assert!(progress.stage(Stage::Downloading).is_ok());
    assert!(progress.cancel());
    assert!(progress.stage(Stage::Installing).is_err());

    let progress = Progress::default();
    assert!(progress.stage(Stage::Testing).is_ok());
    assert!(!progress.cancel());
}

fn asset(name: &str) -> Asset {
    Asset {
        name: name.into(),
        url: format!("https://example.test/{name}"),
        size: 1,
    }
}

fn staging_files(target: &Target) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(target.staging_dir())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|file| {
            file.file_name()
                .to_string_lossy()
                .starts_with(STAGING_PREFIX)
                && file
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "exe" || ext == "part")
        })
        .map(|file| file.path())
        .collect();
    files.sort();
    files
}

fn release() -> Release {
    Release {
        version: Version::parse("0.4.1").unwrap(),
        tag: "v0.4.1".into(),
        page: String::new(),
        notes: String::new(),
        assets: vec![
            asset("Icebreak-0.4.1-x86_64.AppImage"),
            asset("Icebreak-0.4.1-x86_64.AppImage.zsync"),
            asset("Icebreak-0.4.1-aarch64.AppImage"),
            asset("Icebreak-0.4.1-windows-arm64.zip"),
            asset("Icebreak-0.4.1-windows-x64-setup.exe"),
            asset("Icebreak-0.4.1-windows-x64.zip"),
            asset("SHA256SUMS.txt"),
            asset("SHA256SUMS.txt.minisig"),
        ],
    }
}

#[test]
fn only_the_installs_that_own_their_files_are_updated() {
    let folder = tempfile::tempdir().unwrap();
    let app = folder.path().join("Icebreak.AppImage");
    let program = folder.path().join("icebreak.exe");
    let release = release();
    let reason = |source| {
        target_for(&release, source, &program, Some(&app), "").expect_err("not updated here")
    };
    assert!(reason(Source::Manager("Scoop")).contains("Scoop"));
    assert!(reason(Source::Other).contains("can't update itself"));
    if !cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        return;
    }
    // An AppImage in a folder that can be written to.
    let target = target_for(&release, Source::AppImage, &program, Some(&app), "").unwrap();
    assert_eq!(
        target.asset().name,
        format!("Icebreak-0.4.1-{}.AppImage", std::env::consts::ARCH)
    );
    assert_eq!(target.staging_dir(), folder.path());
    assert!(
        target_for(&release, Source::AppImage, &program, None, "")
            .unwrap_err()
            .contains("path")
    );
    // An installed program needs the installer's uninstaller beside it.
    assert!(
        reason(Source::Installer).contains("can't update itself"),
        "no uninstaller"
    );
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    std::fs::write(folder.path().join("unins000.exe"), b"").unwrap();
    let target = target_for(&release, Source::Installer, &program, None, "").unwrap();
    assert_eq!(target.asset().name, "Icebreak-0.4.1-windows-x64-setup.exe");
    assert_eq!(
        target.staging_dir(),
        std::env::temp_dir().join("icebreak-update")
    );
}

#[cfg(target_arch = "x86_64")]
#[test]
fn each_flavour_installs_its_own_file_whatever_the_order() {
    let folder = tempfile::tempdir().unwrap();
    let app = folder.path().join("Icebreak.AppImage");
    let program = folder.path().join("icebreak.exe");
    std::fs::write(folder.path().join("unins000.exe"), b"").unwrap();
    let names = [
        "Icebreak-0.4.1-full-preview-x86_64.AppImage",
        "Icebreak-0.4.1-x86_64.AppImage",
        "Icebreak-0.4.1-full-preview-windows-x64-setup.exe",
        "Icebreak-0.4.1-windows-x64-setup.exe",
        "SHA256SUMS.txt",
        "SHA256SUMS.txt.minisig",
    ];
    for reversed in [false, true] {
        let mut release = release();
        release.assets = names.iter().map(|name| asset(name)).collect();
        if reversed {
            release.assets.reverse();
        }
        let file = |source, flavour| {
            target_for(&release, source, &program, Some(&app), flavour)
                .map(|target| target.asset().name.clone())
        };
        assert_eq!(
            file(Source::AppImage, "").unwrap(),
            "Icebreak-0.4.1-x86_64.AppImage"
        );
        assert_eq!(
            file(Source::AppImage, "-full-preview").unwrap(),
            "Icebreak-0.4.1-full-preview-x86_64.AppImage"
        );
        assert_eq!(
            file(Source::Installer, "").unwrap(),
            "Icebreak-0.4.1-windows-x64-setup.exe"
        );
        assert_eq!(
            file(Source::Installer, "-full-preview").unwrap(),
            "Icebreak-0.4.1-full-preview-windows-x64-setup.exe"
        );
    }
    // The release alone, as every release before the previews.
    let release = release();
    assert!(
        target_for(
            &release,
            Source::AppImage,
            &program,
            Some(&app),
            "-full-preview"
        )
        .is_err(),
        "the preview never takes the release's AppImage"
    );
}

#[cfg(target_arch = "x86_64")]
#[test]
fn a_release_without_its_file_sums_or_signature_is_not_installed() {
    let folder = tempfile::tempdir().unwrap();
    let app = folder.path().join("Icebreak.AppImage");
    let program = folder.path().join("icebreak.exe");
    std::fs::write(folder.path().join("unins000.exe"), b"").unwrap();
    let mut release = release();
    release
        .assets
        .retain(|asset| !asset.name.ends_with("-setup.exe"));
    assert!(
        target_for(&release, Source::Installer, &program, None, "")
            .unwrap_err()
            .contains("no Windows installer")
    );
    release
        .assets
        .retain(|asset| asset.name != "SHA256SUMS.txt.minisig");
    assert!(
        target_for(&release, Source::AppImage, &program, Some(&app), "")
            .unwrap_err()
            .contains("isn't signed")
    );
    release
        .assets
        .retain(|asset| asset.name != "SHA256SUMS.txt");
    assert!(
        target_for(&release, Source::AppImage, &program, Some(&app), "")
            .unwrap_err()
            .contains("SHA256SUMS")
    );
}

#[test]
fn sums_are_read_as_sha256sum_writes_them() {
    let hash = "a".repeat(64);
    let text = format!(
        "{hash}  Icebreak-1.AppImage\n{hash} *binary.exe\nnot a sum line\n{} short\n{} nothex.bin\n",
        "b".repeat(8),
        "z".repeat(64),
    );
    let sums = parse_sums(&text);
    assert_eq!(sums.len(), 2);
    assert_eq!(sums["Icebreak-1.AppImage"], hash);
    assert_eq!(sums["binary.exe"], hash);
}

#[test]
fn the_windows_command_quotes_every_path_and_refuses_odd_ones() {
    let line = windows_command(
        Path::new(r"C:\Temp\icebreak-update\Setup.exe"),
        Path::new(r"C:\Users\Jörg Müller\AppData\Local\Programs\Icebreak\icebreak.exe"),
        &[],
        Path::new(r"C:\Temp\icebreak-update\Setup.log"),
    )
    .unwrap();
    assert_eq!(
        line,
        "start \"\" /wait \"C:\\Temp\\icebreak-update\\Setup.exe\" /SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /MERGETASKS=\"!startonsignin\" /LOG=\"C:\\Temp\\icebreak-update\\Setup.log\" & start \"\" \"C:\\Users\\Jörg Müller\\AppData\\Local\\Programs\\Icebreak\\icebreak.exe\" & del /q \"C:\\Temp\\icebreak-update\\Setup.exe\""
    );
    for odd in [r"C:\100%\icebreak.exe", "C:\\a\"b\\icebreak.exe"] {
        assert_eq!(
            windows_command(Path::new("s.exe"), Path::new(odd), &[], Path::new("s.log")),
            None
        );
    }
    // The arguments the program had come back with it, quoted the same way.
    let line = windows_command(
        Path::new("s.exe"),
        Path::new("y.exe"),
        &["--data-dir".into(), r"D:\My data".into()],
        Path::new("s.log"),
    )
    .unwrap();
    assert!(
        line.contains(r#"start "" "y.exe" "--data-dir" "D:\My data" & del"#),
        "{line}"
    );
    assert_eq!(
        windows_command(
            Path::new("s.exe"),
            Path::new("y.exe"),
            &["100%".into()],
            Path::new("s.log")
        ),
        None
    );
}

/// A small HTTP server on this computer that answers each request from `files`.
fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut request = [0u8; 2048];
            let read = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..read]);
            let path = request
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .trim_start_matches('/')
                .to_owned();
            match files.iter().find(|(name, _)| *name == path) {
                Some((_, body)) => {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(body);
                }
                None => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        }
    });
    format!("http://{address}")
}

fn client() -> reqwest::Client {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    reqwest::Client::new()
}

fn sha(bytes: &[u8]) -> String {
    super::hex(&Sha256::digest(bytes))
}

/// `testdata/NAME.minisig`, which `testdata/sign` made for what a test
/// serves as the sums.
fn signed(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/update/testdata")
        .join(format!("{name}.minisig"));
    std::fs::read(path).unwrap()
}

/// A signature that is good, but the nightly key's on a stable release, or
/// that isn't there, stops the update before the download.
#[test]
fn a_release_without_its_own_signature_is_not_downloaded() {
    let runtime = BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let new = b"#!/bin/sh\nexit 0\n".to_vec();
        let name = "Icebreak-0.4.1-windows-x64-setup.exe";
        let sums = format!("{}  {name}\n", sha(&new)).into_bytes();
        for (signature, error) in [
            (Some(b"".to_vec()), "doesn't check out"),
            (Some(signed("nightly-as-stable")), "doesn't check out"),
            (None, "404"),
        ] {
            let mut files = vec![(name, new.clone()), ("SHA256SUMS.txt", sums.clone())];
            files.extend(signature.map(|body| ("SHA256SUMS.txt.minisig", body)));
            let release = served_release(&serve(files));
            let folder = tempfile::tempdir().unwrap();
            let target = Target::Installer {
                asset: release
                    .assets
                    .iter()
                    .find(|asset| asset.name == name)
                    .unwrap()
                    .clone(),
                program: folder.path().join("icebreak.exe"),
                download_dir: folder.path().join("download"),
            };
            let progress = Arc::new(Progress::default());
            let before = staging_files(&target);
            let result = prepare(&runtime, &client(), &release, &target, progress.clone())
                .await
                .unwrap_err();
            assert!(result.contains(error), "{result}");
            assert_eq!(progress.read().0, Stage::Starting, "nothing was downloaded");
            assert_eq!(staging_files(&target), before);
        }
    });
}

/// A release whose AppImage and sums are served from `base`.
fn served_release(base: &str) -> Release {
    let mut release = release();
    for asset in &mut release.assets {
        asset.url = format!("{base}/{}", asset.name);
    }
    release
}

#[test]
fn a_download_that_matches_its_sum_is_installed() {
    let runtime = BackgroundRuntime::new().unwrap();
    runtime.block_on(matching_download(&runtime));
}

async fn matching_download(runtime: &BackgroundRuntime) {
    let new = b"#!/bin/sh\nexit 0\n".to_vec();
    let name = "Icebreak-0.4.1-windows-x64-setup.exe";
    let sums = format!("{}  {name}\n", sha(&new)).into_bytes();
    let base = serve(vec![
        ("Icebreak-0.4.1-windows-x64-setup.exe", new.clone()),
        ("SHA256SUMS.txt", sums),
        ("SHA256SUMS.txt.minisig", signed("installer")),
    ]);
    let release = served_release(&base);
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("icebreak.exe");
    let target = Target::Installer {
        asset: release
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .unwrap()
            .clone(),
        program: program.clone(),
        download_dir: folder.path().join("download"),
    };
    let progress = Arc::new(Progress::default());
    let prepared = prepare(runtime, &client(), &release, &target, progress.clone())
        .await
        .unwrap();
    let Prepared::Installer { installer, .. } = prepared else {
        panic!("an installer was expected");
    };
    assert_eq!(std::fs::read(&installer).unwrap(), new);
    let (stage, fraction) = progress.read();
    assert_eq!(stage, Stage::Installing);
    assert_eq!(fraction, Some(1.0));
    let path = installer.to_path_buf();
    drop(installer);
    assert!(!path.exists());
}

#[test]
fn a_download_that_does_not_match_leaves_nothing_behind() {
    let runtime = BackgroundRuntime::new().unwrap();
    runtime.block_on(mismatched_download(&runtime));
}

async fn mismatched_download(runtime: &BackgroundRuntime) {
    let name = "Icebreak-0.4.1-windows-x64-setup.exe";
    let sums = format!("{}  {name}\n", sha(b"what was published")).into_bytes();
    let base = serve(vec![
        (
            "Icebreak-0.4.1-windows-x64-setup.exe",
            b"something else".to_vec(),
        ),
        ("SHA256SUMS.txt", sums),
        ("SHA256SUMS.txt.minisig", signed("mismatched")),
    ]);
    let release = served_release(&base);
    let folder = tempfile::tempdir().unwrap();
    let target = Target::Installer {
        asset: release
            .assets
            .iter()
            .find(|a| a.name == name)
            .unwrap()
            .clone(),
        program: folder.path().join("icebreak.exe"),
        download_dir: folder.path().join("download"),
    };
    let before = staging_files(&target);
    let error = prepare(
        runtime,
        &client(),
        &release,
        &target,
        Arc::new(Progress::default()),
    )
    .await
    .unwrap_err();
    assert!(error.contains("doesn't match"), "{error}");
    assert_eq!(staging_files(&target), before);
    // A release that publishes no sum for the file isn't trusted either.
    let base = serve(vec![
        ("Icebreak-0.4.1-windows-x64-setup.exe", b"x".to_vec()),
        ("SHA256SUMS.txt", b"".to_vec()),
        ("SHA256SUMS.txt.minisig", signed("empty")),
    ]);
    let release = served_release(&base);
    let error = prepare(
        runtime,
        &client(),
        &release,
        &target,
        Arc::new(Progress::default()),
    )
    .await
    .unwrap_err();
    assert!(error.contains("couldn't be verified"), "{error}");
}

#[cfg(unix)]
#[test]
fn an_appimage_that_runs_replaces_the_old_one_and_one_that_does_not_is_dropped() {
    let runtime = BackgroundRuntime::new().unwrap();
    runtime.block_on(appimage_download(&runtime));
}

#[cfg(unix)]
async fn appimage_download(runtime: &BackgroundRuntime) {
    use std::os::unix::fs::PermissionsExt;
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let name = "Icebreak-0.4.1-x86_64.AppImage";
    let folder = tempfile::tempdir().unwrap();
    let current = folder.path().join("Icebreak.AppImage");
    std::fs::write(&current, b"old").unwrap();
    for (script, works, signature) in [
        (&b"#!/bin/sh\nexit 0\n"[..], true, "appimage-works"),
        (&b"#!/bin/sh\nexit 3\n"[..], false, "appimage-fails"),
    ] {
        let sums = format!("{}  {name}\n", sha(script)).into_bytes();
        let base = serve(vec![
            ("Icebreak-0.4.1-x86_64.AppImage", script.to_vec()),
            ("SHA256SUMS.txt", sums),
            ("SHA256SUMS.txt.minisig", signed(signature)),
        ]);
        let release = served_release(&base);
        let target = Target::AppImage {
            asset: release
                .assets
                .iter()
                .find(|a| a.name == name)
                .unwrap()
                .clone(),
            current: current.clone(),
        };
        let result = prepare(
            runtime,
            &client(),
            &release,
            &target,
            Arc::new(Progress::default()),
        )
        .await;
        assert!(staging_files(&target).is_empty());
        if works {
            assert!(matches!(result, Ok(Prepared::Replaced(path)) if path == current));
            assert_eq!(std::fs::read(&current).unwrap(), script);
            assert_eq!(
                std::fs::metadata(&current).unwrap().permissions().mode() & 0o111,
                0o111
            );
        } else {
            assert!(result.unwrap_err().contains("start-up check"));
            // The program that works is still there.
            assert_ne!(std::fs::read(&current).unwrap(), script);
        }
    }
}
