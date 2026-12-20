use super::*;

/// Gives `path` Icebreak's own protected DACL ([`super::own_dacl_sddl`]),
/// with `extras` granted, unless it has it already. What the folder holds
/// inherits it, so nothing the folders above hold reaches a file here.
/// Writing a DACL takes `WRITE_DAC`, which the folder's owner holds.
pub(super) fn set_own_dacl(
    path: &Path,
    extras: &[(PSID, u32, bool)],
) -> std::result::Result<(), String> {
    let user = UserSid::current()?;
    let user = sid_text(user.sid())?;
    let mut texts = Vec::new();
    for (sid, mask, inherited) in extras {
        texts.push((sid_text(*sid)?, *mask, *inherited));
    }
    let extras: Vec<(&str, u32, bool)> = texts
        .iter()
        .map(|(sid, mask, inherited)| (sid.as_str(), *mask, *inherited))
        .collect();
    let sddl = super::super::own_dacl_sddl(&user, &extras);
    let wanted = descriptor(&sddl)?;
    let wanted_text = descriptor_sddl(wanted.0, DACL_SECURITY_INFORMATION)?;
    let name = wide(path.as_os_str());
    let mut current = std::ptr::null_mut();
    // SAFETY: a NUL-terminated path; the descriptor is freed by `Local`.
    let read = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut current,
        )
    };
    let current = Local(current);
    if read == ERROR_SUCCESS
        && descriptor_sddl(current.0, DACL_SECURITY_INFORMATION)
            .is_ok_and(|text| super::super::is_own_dacl(&text, &wanted_text))
    {
        return Ok(());
    }
    let mut present = 0;
    let mut defaulted = 0;
    let mut dacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: a descriptor `descriptor` made; the out-parameters are
    // written by the call.
    if unsafe {
        GetSecurityDescriptorDacl(
            wanted.0,
            &raw mut present,
            &raw mut dacl,
            &raw mut defaulted,
        )
    } == 0
        || present == 0
    {
        return Err(format!(
            "Icebreak's DACL for `{}` could not be made",
            path.display()
        ));
    }
    // SAFETY: a NUL-terminated path and an ACL inside a live descriptor.
    let written = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            dacl,
            std::ptr::null(),
        )
    };
    if written != ERROR_SUCCESS {
        return Err(format!(
            "`{}` could not be given Icebreak's own DACL (error {written})",
            path.display()
        ));
    }
    Ok(())
}

/// The store and the cache as every start needs them, made by Icebreak at
/// Medium before the self-test: the cache labelled Low
/// ([`prepare_low_folder`]), and both with Icebreak's own DACL, the store
/// also readable by ALL APPLICATION PACKAGES (the AppContainer reads it;
/// a Low token outside it still can, which one package's ACE would
/// prevent). The container's cache gets its grant at launch.
pub fn prepare_folders(
    store: &Path,
    cache: &Path,
) -> std::result::Result<super::super::LowFolder, String> {
    std::fs::create_dir_all(store)
        .map_err(|error| format!("`{}` could not be made ({error})", store.display()))?;
    let all_packages = SidString::parse(super::super::ALL_PACKAGES_SID)?;
    set_own_dacl(
        store,
        &[(all_packages.0, super::super::Access::Read.mask(), true)],
    )?;
    let label = prepare_low_folder(cache)?;
    // AppContainers pass through to the container's own cache inside;
    // this folder only, so they see nothing the Low helper keeps here.
    set_own_dacl(
        cache,
        &[(all_packages.0, super::super::Access::Traverse.mask(), false)],
    )?;
    Ok(label)
}

/// Adds an ACE granting `sid` `access` to `path`'s DACL, keeping every
/// entry it has. Writing a DACL takes `WRITE_DAC`, which the folder's owner
/// holds whatever the DACL says.
pub(super) fn add_ace(
    path: &Path,
    sid: PSID,
    access: u32,
    inheritance: u32,
    revoke: Option<PSID>,
) -> std::result::Result<(), String> {
    let name = wide(path.as_os_str());
    let mut old_dacl: *mut ACL = std::ptr::null_mut();
    let mut old_descriptor = std::ptr::null_mut();
    // SAFETY: a NUL-terminated path; the out-parameters point into a
    // descriptor the call allocates, freed by `Local`.
    let read = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut old_dacl,
            std::ptr::null_mut(),
            &raw mut old_descriptor,
        )
    };
    let old_descriptor = Local(old_descriptor);
    if read != ERROR_SUCCESS {
        return Err(format!(
            "the ACL of `{}` could not be read (error {read})",
            path.display()
        ));
    }
    // Already there, and nothing to take away: no write, so a start
    // doesn't walk everything under the folder again.
    if let Ok(current) = descriptor_sddl(old_descriptor.0, DACL_SECURITY_INFORMATION) {
        let wanted = sid_text(sid).and_then(|sid| {
            let ace = super::super::ace_sddl(&sid, access, inheritance != NO_INHERITANCE);
            let written = descriptor(&format!("D:{ace}"))?;
            descriptor_sddl(written.0, DACL_SECURITY_INFORMATION)
        });
        let revoked_gone = match revoke {
            Some(revoked) => sid_text(revoked).is_ok_and(|sid| !current.contains(&sid)),
            None => true,
        };
        if let Ok(wanted) = wanted
            && let Some(ace) = wanted.get(wanted.find('(').unwrap_or(0)..)
            && current.contains(ace)
            && revoked_gone
        {
            return Ok(());
        }
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: access,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: inheritance,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.cast(),
        },
    };
    let mut entries = vec![entry];
    if let Some(revoked) = revoke {
        // Every ACE that names `revoked`, taken away.
        entries.push(EXPLICIT_ACCESS_W {
            grfAccessPermissions: 0,
            grfAccessMode: REVOKE_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: revoked.cast(),
            },
        });
    }
    let mut new_dacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: complete entries, the old ACL from the live descriptor, and
    // a new ACL the call allocates, freed by `Local`.
    let merged = unsafe {
        SetEntriesInAclW(
            entries.len() as u32,
            entries.as_ptr(),
            old_dacl,
            &raw mut new_dacl,
        )
    };
    let new_dacl_owned = Local(new_dacl.cast());
    if merged != ERROR_SUCCESS {
        return Err(format!(
            "the ACL of `{}` could not be extended (error {merged})",
            path.display()
        ));
    }
    // SAFETY: a NUL-terminated path and a complete ACL.
    let written = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            new_dacl_owned.0.cast::<ACL>().cast_const(),
            std::ptr::null(),
        )
    };
    if written != ERROR_SUCCESS {
        return Err(format!(
            "the ACL of `{}` could not be written (error {written})",
            path.display()
        ));
    }
    Ok(())
}

/// A security descriptor made from SDDL, freed with it.
pub(super) fn descriptor(sddl: &str) -> std::result::Result<Local, String> {
    let text = wide(OsStr::new(sddl));
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: a NUL-terminated SDDL string; the descriptor is allocated
    // on success and freed by `Local`.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            1,
            &raw mut descriptor,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(format!(
            "the Low label could not be made ({})",
            last_error()
        ));
    }
    Ok(Local(descriptor))
}

/// `path`'s mandatory label as SDDL (`S:...`, empty when it has none).
/// Reading it takes `READ_CONTROL`, which the owner always holds.
pub(super) fn label_sddl(path: &Path) -> std::result::Result<String, String> {
    let name = wide(path.as_os_str());
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: a NUL-terminated path; the descriptor is LocalAlloc'd on
    // success and freed by `Local`.
    let code = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    let descriptor = Local(descriptor);
    if code != ERROR_SUCCESS {
        return Err(format!(
            "the label of `{}` could not be read (error {code})",
            path.display()
        ));
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a descriptor the call above made; the string is LocalAlloc'd.
    let converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor.0,
            1,
            LABEL_SECURITY_INFORMATION,
            &raw mut text,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 || text.is_null() {
        return Err(format!(
            "the label of `{}` could not be written out ({})",
            path.display(),
            last_error()
        ));
    }
    let text = Local(text.cast());
    // SAFETY: a NUL-terminated UTF-16 string the call made.
    let sddl = unsafe {
        let start = text.0.cast::<u16>();
        let mut length = 0;
        while *start.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
    };
    Ok(sddl)
}

pub(super) fn is_low(path: &Path) -> bool {
    folder_is_low(path)
}

/// Whether `path` carries the Low label the cache needs, read from the
/// folder's own security (for the Windows tests and the log).
pub fn folder_is_low(path: &Path) -> bool {
    label_sddl(path).is_ok_and(|sddl| super::super::has_low_label(&sddl))
}

/// Labels an existing `path` Low. `SetNamedSecurityInfoW` also carries
/// the inheritable label down to what the folder holds, so it takes
/// `WRITE_OWNER` on the folder and on each file in it. The Win32 error
/// on failure.
pub(super) fn set_low_label(path: &Path) -> std::result::Result<(), u32> {
    let descriptor = descriptor(LOW_LABEL_SDDL).map_err(|_| 0u32)?;
    let mut present = 0;
    let mut defaulted = 0;
    let mut sacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: a descriptor `descriptor` made; the out-parameters are
    // written by the call.
    if unsafe {
        GetSecurityDescriptorSacl(
            descriptor.0,
            &raw mut present,
            &raw mut sacl,
            &raw mut defaulted,
        )
    } == 0
        || present == 0
    {
        return Err(0);
    }
    let name = wide(path.as_os_str());
    // SAFETY: a NUL-terminated path and a SACL inside a live descriptor.
    let error = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
            sacl,
        )
    };
    if error != ERROR_SUCCESS {
        return Err(error);
    }
    Ok(())
}

/// Makes the folder `path` with the Low label in its security descriptor
/// (the DACL is inherited as for any folder). A process may give an
/// object it creates a label up to its own level without `WRITE_OWNER`,
/// which is how a Medium Icebreak makes a Low folder anywhere it may make a
/// folder at all.
pub(super) fn create_low_folder(path: &Path) -> std::result::Result<(), String> {
    let descriptor = descriptor(LOW_LABEL_SDDL)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let name = wide(path.as_os_str());
    // SAFETY: a NUL-terminated path and complete attributes whose
    // descriptor lives across the call.
    if unsafe { CreateDirectoryW(name.as_ptr(), &raw const attributes) } == 0 {
        let refused = last_error();
        // A Windows that refuses a SACL at creation (it asks for a
        // privilege, 1314): the plain folder, labelled below.
        std::fs::create_dir(path).map_err(|error| {
            format!(
                "`{}` could not be made ({refused} with the Low label, {error} without)",
                path.display()
            )
        })?;
    }
    if is_low(path) {
        return Ok(());
    }
    // Made, but without the label: Icebreak owns the new, empty folder,
    // and an owner may write its DACL whatever it says, so it grants
    // itself WRITE_OWNER there, which is what labelling takes.
    let user = UserSid::current()?;
    add_ace(
        path,
        user.sid(),
        WRITE_OWNER | READ_CONTROL,
        NO_INHERITANCE,
        None,
    )?;
    set_low_label(path).map_err(|error| {
        format!(
            "`{}` was made but could not be labelled Low (error {error})",
            path.display()
        )
    })
}

/// The token user's SID of this process, in the buffer it was read into.
pub(super) struct UserSid(pub(super) Vec<u64>);

impl UserSid {
    pub(super) fn current() -> std::result::Result<Self, String> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: the pseudo-handle of this process; `token` is written on
        // success and owned below.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(format!(
                "Icebreak's token could not be read ({})",
                last_error()
            ));
        }
        // SAFETY: a handle the call above opened.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut needed = 0;
        // SAFETY: a size query.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                std::ptr::null_mut(),
                0,
                &raw mut needed,
            );
        }
        // u64s, so the SID inside is aligned as TOKEN_USER wants.
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
        // SAFETY: a buffer at least as large as the first call asked for.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &raw mut needed,
            )
        } == 0
        {
            return Err(format!(
                "Icebreak's user could not be read ({})",
                last_error()
            ));
        }
        Ok(UserSid(buffer))
    }

    pub(super) fn sid(&self) -> PSID {
        // SAFETY: the buffer holds a TOKEN_USER the call wrote.
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}
