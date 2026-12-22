/// Whether a folder's security, written out as SDDL, carries the Low label in
/// a form that does its job: a mandatory label ACE for the Low level (`LW`, or
/// its SID) that applies to the folder itself (not inherit-only) and is
/// inherited by the files and folders made in it (`OI` and `CI`), with no-write-up
/// as its policy. A label without the inheritance would let the helper write
/// the folder but not a file it then made there.
pub fn has_low_label(sddl: &str) -> bool {
    let Some(start) = sddl.find("S:") else {
        return false;
    };
    sddl[start..].split('(').skip(1).any(|ace| {
        let ace = ace.split(')').next().unwrap_or_default();
        let fields: Vec<&str> = ace.split(';').collect();
        let [kind, flags, rights, _, _, sid, ..] = fields.as_slice() else {
            return false;
        };
        // Flags and rights are runs of two-letter codes: `CIOI` holds `CI`
        // and `OI`, not `IO`.
        let codes = |field: &str| -> Vec<String> {
            field
                .as_bytes()
                .chunks(2)
                .map(|pair| String::from_utf8_lossy(pair).into_owned())
                .collect()
        };
        let flags = codes(flags);
        let rights = codes(rights);
        let has = |list: &[String], code: &str| list.iter().any(|item| item == code);
        *kind == "ML"
            && has(&flags, "OI")
            && has(&flags, "CI")
            && !has(&flags, "IO")
            && (rights.is_empty() || has(&rights, "NW"))
            && (*sid == "LW" || *sid == "S-1-16-4096")
    })
}

/// How the cache came to carry the Low label, for the sandbox check.
///
/// Setting a mandatory label on an existing object takes `WRITE_OWNER` on it,
/// which the owner does not get by owning it (only `READ_CONTROL` and
/// `WRITE_DAC`), and which a folder under `C:\` made by a person who isn't
/// elevated doesn't grant: there `Authenticated Users` have Modify and nothing
/// more. A folder made with the label in its security descriptor needs no such
/// right, as long as the label is no higher than the maker's own level, so a
/// cache that can't be labelled is made again that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LowFolder {
    /// It was labelled Low already, by an earlier start.
    AlreadyLow,
    /// It didn't exist and was made with the label.
    Created,
    /// It existed and was labelled in place.
    Labelled,
    /// It existed, couldn't be labelled, and was replaced by a labelled one;
    /// its compiled modules are compiled again once.
    Replaced,
}

impl LowFolder {
    pub fn describe(self) -> &'static str {
        match self {
            LowFolder::AlreadyLow => "labelled Low (it already was)",
            LowFolder::Created => "labelled Low (made with the label by Icebreak)",
            LowFolder::Labelled => "labelled Low (labelled in place by Icebreak)",
            LowFolder::Replaced => {
                "labelled Low (the old cache could not be relabelled, so Icebreak made a new one with the label; plugins compile once again)"
            }
        }
    }
}

/// `PROCESS_CREATION_MITIGATION_POLICY_*`, from `<winbase.h>` (macros, so not
/// in `windows-sys`): the mitigations set at creation, on from the first
/// instruction. DEP and SEHOP; the heap aborts on corruption; bottom-up and
/// high-entropy ASLR; strict handle checks (a bad handle is an exception, not
/// a silent success); no extension points (AppInit DLLs, IMEs, Winsock
/// providers); images from the system only (no remote, no Low-labelled,
/// System32 first); no dynamic code (QuickJS runs bytecode with no JIT); no fonts.
/// Not here: win32k lockdown and Microsoft-signed images only, which the helper
/// sets on itself once its own startup is past (`sandbox/windows.rs`).
pub const CREATION_MITIGATIONS: u64 = DEP_ENABLE
    | SEHOP_ENABLE
    | HEAP_TERMINATE_ALWAYS_ON
    | BOTTOM_UP_ASLR_ALWAYS_ON
    | HIGH_ENTROPY_ASLR_ALWAYS_ON
    | STRICT_HANDLE_CHECKS_ALWAYS_ON
    | EXTENSION_POINT_DISABLE_ALWAYS_ON
    | PROHIBIT_DYNAMIC_CODE_ALWAYS_ON
    | FONT_DISABLE_ALWAYS_ON
    | IMAGE_LOAD_NO_REMOTE_ALWAYS_ON
    | IMAGE_LOAD_NO_LOW_LABEL_ALWAYS_ON
    | IMAGE_LOAD_PREFER_SYSTEM32_ALWAYS_ON;

pub const DEP_ENABLE: u64 = 0x01;

pub const SEHOP_ENABLE: u64 = 0x04;

pub const HEAP_TERMINATE_ALWAYS_ON: u64 = 1 << 12;

pub const BOTTOM_UP_ASLR_ALWAYS_ON: u64 = 1 << 16;

pub const HIGH_ENTROPY_ASLR_ALWAYS_ON: u64 = 1 << 20;

pub const STRICT_HANDLE_CHECKS_ALWAYS_ON: u64 = 1 << 24;

pub const WIN32K_SYSTEM_CALL_DISABLE_ALWAYS_ON: u64 = 1 << 28;

pub const EXTENSION_POINT_DISABLE_ALWAYS_ON: u64 = 1 << 32;

pub const PROHIBIT_DYNAMIC_CODE_ALWAYS_ON: u64 = 1 << 36;

pub const BLOCK_NON_MICROSOFT_BINARIES_ALWAYS_ON: u64 = 1 << 44;

pub const FONT_DISABLE_ALWAYS_ON: u64 = 1 << 48;

pub const IMAGE_LOAD_NO_REMOTE_ALWAYS_ON: u64 = 1 << 52;

pub const IMAGE_LOAD_NO_LOW_LABEL_ALWAYS_ON: u64 = 1 << 56;

pub const IMAGE_LOAD_PREFER_SYSTEM32_ALWAYS_ON: u64 = 1 << 60;

/// `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED`: the process may not create
/// processes, however it asks. The job's process count says the same; two
/// walls for the one thing an escaped guest wants most.
pub const CHILD_PROCESS_RESTRICTED: u32 = 0x01;
