use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn the_command_line_quotes_what_windows_would_split() {
    assert_eq!(
        command_line(
            Path::new(r"C:\Icebreak\icebreak-plugins.exe"),
            &args(&["run"])
        ),
        r"C:\Icebreak\icebreak-plugins.exe run"
    );
    assert_eq!(
        command_line(
            Path::new(r"C:\Program Files\Icebreak\icebreak-plugins.exe"),
            &args(&["--cache", r"C:\Users\a b\plugins\cache\"])
        ),
        r#""C:\Program Files\Icebreak\icebreak-plugins.exe" --cache "C:\Users\a b\plugins\cache\\""#,
        "a trailing backslash inside quotes is doubled"
    );
    assert_eq!(
        command_line(Path::new("x"), &args(&["", r#"say "hi" \"there""#])),
        r#"x "" "say \"hi\" \\\"there\"""#
    );
    assert_eq!(
        command_line(Path::new("x"), &args(&["tab\there"])),
        "x \"tab\there\""
    );
}

#[test]
fn the_environment_block_is_sorted_and_double_terminated() {
    let block = environment_block(&[
        (OsString::from("b"), OsString::from("2")),
        (OsString::from("A"), OsString::from("1")),
        (OsString::from("SystemRoot"), OsString::from(r"C:\Windows")),
    ]);
    let text = String::from_utf16(&block).unwrap();
    assert_eq!(text, "A=1\0b=2\0SystemRoot=C:\\Windows\0\0");
    assert_eq!(environment_block(&[]), vec![0, 0], "empty is two NULs");
}

#[test]
fn the_job_plan_ends_with_icebreak_and_holds_one_process() {
    let plan = JobPlan::new(2048 << 20);
    assert_ne!(plan.limit_flags & LIMIT_KILL_ON_JOB_CLOSE, 0);
    assert_ne!(plan.limit_flags & LIMIT_ACTIVE_PROCESS, 0);
    assert_ne!(plan.limit_flags & LIMIT_JOB_MEMORY, 0);
    assert_ne!(plan.limit_flags & LIMIT_DIE_ON_UNHANDLED_EXCEPTION, 0);
    assert_eq!(plan.active_processes, 1);
    assert_eq!(plan.memory_bytes, 2048 << 20);
    assert_eq!(plan.ui_restrictions, UILIMIT_ALL);
    // Windows 10's valid UI bits: no IME (0x100), no INJECTION (0x200).
    assert_eq!(UILIMIT_ALL, 0xff);
    // Nothing that caps time: a plugin may run all day.
    assert_eq!(plan.limit_flags & 0x2, 0, "no per-process time limit");
    assert_eq!(plan.limit_flags & 0x4, 0, "no per-job time limit");
}

#[test]
fn the_grants_are_the_helper_folder_the_store_and_the_cache_only() {
    // Built with `join`, so the test reads the same on a Linux runner,
    // where a backslash is not a separator.
    let data = PathBuf::from("Users").join("a").join("icebreak");
    let plugins = data.join("plugins");
    let confine = Confine {
        store: plugins.join("store"),
        cache: container_cache(&plugins.join("cache")),
        memory_bytes: 1,
    };
    let install = PathBuf::from("Program Files").join("Icebreak");
    let list = grants(&install.join("icebreak-plugins.exe"), &confine);
    let paths: Vec<&PathBuf> = list.iter().map(|grant| &grant.path).collect();
    assert_eq!(
        paths,
        [
            &install,
            &plugins,
            &plugins.join("cache"),
            &confine.store,
            &confine.cache
        ]
    );
    assert_eq!(list[0].access, Access::ReadExecute);
    // What a Low helper outside the container also reads is never
    // granted to one package: that ACE alone denies a Low token.
    assert_eq!(list[0].who, Who::AllPackages);
    assert!(!list[0].own, "the install folder keeps its own ACL");
    // The folders above the container's cache: passed through only,
    // by ALL APPLICATION PACKAGES, nothing written there.
    for grant in &list[1..3] {
        assert_eq!(grant.access, Access::Traverse);
        assert_eq!(grant.who, Who::AllPackages);
        assert!(!grant.own && !grant.label_low);
    }
    assert_eq!(Access::Traverse.mask() & 0x1, 0, "no listing");
    assert_eq!(
        Access::Traverse.mask() & 0x0012_0116 & !0x0012_0000,
        0,
        "no writing"
    );
    assert_eq!(list[3].access, Access::Read);
    assert_eq!(list[3].who, Who::AllPackages);
    assert!(list[3].own, "the store's DACL is Icebreak's own");
    assert!(!list[3].label_low, "the store stays Medium: only read");
    assert_eq!(list[4].access, Access::ReadWrite);
    // Writable cache: only this package, never every AppContainer app.
    assert_eq!(list[4].who, Who::Package);
    assert!(list[4].own);
    assert!(
        list[4].label_low,
        "the cache is labelled Low so Low may write it"
    );
    // The data directory itself is never granted.
    assert!(list.iter().all(|grant| grant.path != data));
}

#[test]
fn the_creation_mitigations_prohibit_dynamic_code_and_leave_startup_alone() {
    let on = CREATION_MITIGATIONS;
    for bit in [
        DEP_ENABLE,
        SEHOP_ENABLE,
        HEAP_TERMINATE_ALWAYS_ON,
        BOTTOM_UP_ASLR_ALWAYS_ON,
        HIGH_ENTROPY_ASLR_ALWAYS_ON,
        STRICT_HANDLE_CHECKS_ALWAYS_ON,
        EXTENSION_POINT_DISABLE_ALWAYS_ON,
        PROHIBIT_DYNAMIC_CODE_ALWAYS_ON,
        FONT_DISABLE_ALWAYS_ON,
        IMAGE_LOAD_NO_REMOTE_ALWAYS_ON,
        IMAGE_LOAD_NO_LOW_LABEL_ALWAYS_ON,
        IMAGE_LOAD_PREFER_SYSTEM32_ALWAYS_ON,
    ] {
        assert_ne!(on & bit, 0, "{bit:#x}");
    }
    assert_eq!(
        on & WIN32K_SYSTEM_CALL_DISABLE_ALWAYS_ON,
        0,
        "set after startup instead"
    );
    assert_eq!(
        on & BLOCK_NON_MICROSOFT_BINARIES_ALWAYS_ON,
        0,
        "the helper isn't Microsoft's"
    );
    // The winbase.h positions: each ALWAYS_ON bit sits at a multiple of four.
    assert_eq!(EXTENSION_POINT_DISABLE_ALWAYS_ON, 0x1_0000_0000);
    assert_eq!(IMAGE_LOAD_PREFER_SYSTEM32_ALWAYS_ON, 0x1000_0000_0000_0000);
    assert_eq!(CHILD_PROCESS_RESTRICTED, 1);
}

#[test]
fn the_container_name_is_one_the_profile_api_takes() {
    assert!(CONTAINER_NAME.len() < 64);
    assert!(
        CONTAINER_NAME
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.')
    );
}

#[test]
fn icebreak_s_own_dacl_is_protected_and_names_only_its_own() {
    let sddl = own_dacl_sddl(
        "S-1-5-21-1-2-3-1001",
        &[(ALL_PACKAGES_SID, Access::Read.mask(), true)],
    );
    assert_eq!(
        sddl,
        "D:P(A;OICI;FA;;;S-1-5-21-1-2-3-1001)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x120089;;;S-1-15-2-1)"
    );
    assert!(!own_dacl_sddl("S-1-5-21-1-2-3-1001", &[]).contains("S-1-15"));
    // The cache root: passed through by AppContainers, this folder only.
    assert!(
        own_dacl_sddl(
            "S-1-5-21-1-2-3-1001",
            &[(ALL_PACKAGES_SID, Access::Traverse.mask(), false)]
        )
        .ends_with("(A;;0x1000a0;;;S-1-15-2-1)")
    );
    assert_eq!(Access::ReadExecute.mask(), 0x1200a9);
    assert_eq!(Access::ReadWrite.mask(), 0x13019f);
}

/// The masks are the SDK's, where the SDK is at hand.
#[cfg(windows)]
#[test]
fn the_access_masks_are_the_sdk_s() {
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    };
    assert_eq!(Access::Read.mask(), FILE_GENERIC_READ);
    assert_eq!(
        Access::ReadExecute.mask(),
        FILE_GENERIC_READ | FILE_GENERIC_EXECUTE
    );
    assert_eq!(
        Access::ReadWrite.mask(),
        FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE
    );
}

#[test]
fn a_dacl_reads_as_ours_only_when_protected_with_the_same_aces() {
    let wanted = "D:P(A;OICI;FA;;;S-1-5-21-1-2-3-1001)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
    // Windows writes it back with AI and its own order.
    assert!(is_own_dacl(
        "O:S-1-5-21-1-2-3-1001D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-21-1-2-3-1001)",
        wanted
    ));
    // Not protected: what the parent holds still reaches in.
    assert!(!is_own_dacl(
        "D:AI(A;OICI;FA;;;S-1-5-21-1-2-3-1001)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)",
        wanted
    ));
    // A package ACE more (an older build's grant).
    assert!(!is_own_dacl(
        "D:PAI(A;OICI;FA;;;S-1-5-21-1-2-3-1001)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;S-1-15-2-9-9)",
        wanted
    ));
    assert!(!is_own_dacl("", wanted));
}

#[test]
fn the_low_label_the_cache_is_made_with_reads_back_as_low() {
    assert!(has_low_label(LOW_LABEL_SDDL));
    // As Windows writes it back: inherited, auto-inherited SACL.
    assert!(has_low_label("S:AI(ML;OICIID;NW;;;LW)"));
    assert!(has_low_label(
        "O:S-1-5-21-1-2-3-1001D:(A;;FA;;;SY)S:(ML;CIOI;NW;;;S-1-16-4096)"
    ));
    // No rights field means no-write-up, the default policy.
    assert!(has_low_label("S:(ML;OICI;;;;LW)"));
}

#[test]
fn a_label_that_does_not_make_the_cache_writable_at_low_is_not_low() {
    // None at all: Medium by default.
    assert!(!has_low_label(""));
    assert!(!has_low_label("D:(A;OICI;FA;;;SY)"));
    // The folder alone: a file the helper makes in it would be Medium.
    assert!(!has_low_label("S:(ML;;NW;;;LW)"));
    assert!(!has_low_label("S:(ML;OI;NW;;;LW)"));
    // For what it holds only, not the folder.
    assert!(!has_low_label("S:(ML;OICIIO;NW;;;LW)"));
    assert!(!has_low_label("S:(ML;IOOICI;NW;;;LW)"));
    // Medium or High.
    assert!(!has_low_label("S:(ML;OICI;NW;;;ME)"));
    assert!(!has_low_label("S:(ML;OICI;NW;;;HI)"));
    // An audit ACE for Low is not a label.
    assert!(!has_low_label("S:(AU;OICI;FA;;;LW)"));
    // Broken text.
    assert!(!has_low_label("S:(ML;OICI"));
}

#[test]
fn each_way_the_cache_got_its_label_says_it_is_low() {
    for outcome in [
        LowFolder::AlreadyLow,
        LowFolder::Created,
        LowFolder::Labelled,
        LowFolder::Replaced,
    ] {
        assert!(
            outcome.describe().starts_with("labelled Low"),
            "{outcome:?}"
        );
    }
    assert!(
        LowFolder::Replaced
            .describe()
            .contains("compile once again")
    );
}
