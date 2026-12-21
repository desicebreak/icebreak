use super::*;

#[test]
fn a_full_job_is_reported_whole() {
    let state = JobState {
        in_job: true,
        kill_on_close: true,
        active_processes: Some(1),
        memory_bytes: Some((2048 + 256) << 20),
        die_on_exception: true,
        ui_restrictions: UI_ALL,
    };
    let (applied, missing) = describe_job(&state);
    assert_eq!(
        applied,
        [
            "job",
            "one process",
            "job memory 2304 MiB",
            "no error dialogs",
            "no desktop"
        ]
    );
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn no_job_is_one_sentence() {
    let (applied, missing) = describe_job(&JobState::default());
    assert!(applied.is_empty());
    assert_eq!(missing.len(), 1);
    assert!(missing[0].contains("outside a job object"), "{missing:?}");
}

#[test]
fn each_missing_limit_is_named() {
    let state = JobState {
        in_job: true,
        kill_on_close: false,
        active_processes: Some(4),
        memory_bytes: None,
        die_on_exception: false,
        ui_restrictions: UI_ALL & !0x4,
    };
    let (applied, missing) = describe_job(&state);
    assert!(applied.is_empty(), "{applied:?}");
    assert_eq!(missing.len(), 4, "{missing:?}");
    assert!(missing.iter().any(|line| line.contains("4 processes")));
    assert!(
        missing
            .iter()
            .any(|line| line.contains("no memory ceiling"))
    );
    assert!(missing.iter().any(|line| line.contains("desktop")));
}

#[test]
fn the_mitigations_end_with_the_win32k_lockdown_and_set_known_bits() {
    assert_eq!(MITIGATIONS.last().map(|m| m.name), Some("no win32k"));
    for mitigation in MITIGATIONS {
        assert!(
            mitigation.flags != 0 && mitigation.flags < 8,
            "{mitigation:?}"
        );
    }
    // The classes, from winnt.h's PROCESS_MITIGATION_POLICY.
    let classes: Vec<i32> = MITIGATIONS.iter().map(|m| m.policy).collect();
    assert_eq!(classes, [13, 6, 10, 8, 2, 4]);
}

#[test]
fn the_privilege_step_keeps_bypass_traverse_checking_and_says_so() {
    assert_eq!(TRAVERSE_PRIVILEGE, "SeChangeNotifyPrivilege");
    assert!(NO_PRIVILEGES.starts_with("no privileges"));
    assert!(NO_PRIVILEGES.contains("traverse"));
}

#[test]
fn the_cache_label_is_read_as_low_only_when_low_may_write_under_it() {
    assert!(has_low_label(LOW_LABEL_SDDL));
    assert!(has_low_label("S:AI(ML;OICIID;NW;;;LW)"));
    assert!(has_low_label("S:(ML;CIOI;NW;;;S-1-16-4096)"));
    assert!(!has_low_label(""));
    assert!(!has_low_label("S:(ML;;NW;;;LW)"));
    assert!(!has_low_label("S:(ML;OICIIO;NW;;;LW)"));
    assert!(!has_low_label("S:(ML;OICI;NW;;;ME)"));
    assert!(!has_low_label("S:(ML;OICI;NR;;;LW)"));
}

#[test]
fn the_low_label_is_no_write_up_for_low() {
    assert_eq!(LOW_LABEL_SDDL, "S:(ML;OICI;NW;;;LW)");
    assert_eq!(LOW_INTEGRITY_SID, "S-1-16-4096");
    assert_eq!(LOW_RID, 4096);
}
