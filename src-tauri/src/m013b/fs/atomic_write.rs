// FILE: src-tauri/src/m013b/fs/atomic_write.rs
// START_MODULE_CONTRACT
//   PURPOSE: Publish complete document bytes through a held destination directory.
//   SCOPE: Temporary file lifetime, permission preservation, namespace publication and durability.
//   DEPENDS: M-010 validation supplied by M-002, crate::m013b::fs (parent
//            staging), m013b::error (IpcError), rustix, libc, windows-sys, std::fs.
//   LINKS: M-002, V-M-002, C-FS-ATOMIC-DOCUMENT-WRITE.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   fail_next_directory_sync - test-only, one-shot failure for the public save route.
//   refuse_next_exclusive_rename - test-only, one-shot unsupported exclusive rename on Unix.
//   fail_next_reservation_check - test-only, one-shot failure of the reservation fstat (1) or name lookup (2).
//   missing_parents - track the directory entries created by an ordinary save.
//   force_next_sandbox_route - test-only, one-shot use of the sandbox replacement route on macOS.
//   skew_next_sweep_clock - test-only, moves the clock used by the stale staging sweep.
//   write - stage and publish a complete document through its pinned parent.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-FS-ATOMIC-DOCUMENT-WRITE T-001: pinned-directory staging, publication and durability on Unix and Windows.
//   - C-FS-ATOMIC-DOCUMENT-WRITE review round 3: reserve a new name with an exclusive create where the volume
//     cannot rename exclusively (exFAT); keep extended attributes; refuse incompatible owners, hard links and
//     unreadable folders as MT_FS_INCOMPATIBLE_DESTINATION; fall back to the volume serial and file index on
//     Windows volumes without 128-bit file IDs.
//   - C-FS-ATOMIC-DOCUMENT-WRITE 2.9.2 review: the exclusive-reservation fallback removes its reservation
//     when the reservation cannot be examined (fstat or name lookup fails).
//   - C-FS-ATOMIC-SANDBOX-SAVE T-001: under an App Sandbox single-file grant (parent not openable or stage not
//     creatable, access denied) save through the item-replacement directory and an atomic item replacement.
//   - C-FS-SAVE-FAILURE-GUIDANCE T-001/T-002: classify write failures through from_write_io, report a folder at the
//     target, and remove stale exact-pattern staging files once per directory after an acknowledged save.
// END_CHANGE_SUMMARY

use std::io;
use std::path::{Path, PathBuf};

use super::IpcError;

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WritePhase {
    StageCreate,
    StageWrite,
    StageSync,
    Publish,
    DirectorySync,
}

// Test-only: send the next write through the sandbox replacement route.
#[cfg(all(test, target_os = "macos"))]
thread_local! {
    static FORCE_SANDBOX_ROUTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(test, target_os = "macos"))]
pub(crate) fn force_next_sandbox_route() {
    FORCE_SANDBOX_ROUTE.set(true);
}

#[cfg(test)]
thread_local! {
    static FAIL_DIRECTORY_SYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn fail_next_directory_sync() {
    FAIL_DIRECTORY_SYNC.set(true);
}

// Test-only: seconds added to the clock used by the stale staging sweep.
#[cfg(test)]
thread_local! {
    static SWEEP_CLOCK_SKEW: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn skew_next_sweep_clock(seconds: i64) {
    SWEEP_CLOCK_SKEW.set(seconds);
}

#[cfg(all(test, windows))]
thread_local! {
    static REFUSE_FILE_ID_INFO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(test, unix))]
thread_local! {
    static REFUSE_EXCLUSIVE_RENAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(test, unix))]
pub(crate) fn refuse_next_exclusive_rename() {
    REFUSE_EXCLUSIVE_RENAME.set(true);
}

// Step of the reservation check to fail once: 1 = fstat, 2 = name lookup.
#[cfg(all(test, unix))]
thread_local! {
    static FAIL_RESERVATION_CHECK: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, unix))]
pub(crate) fn fail_next_reservation_check(step: u8) {
    FAIL_RESERVATION_CHECK.set(step);
}

pub(super) fn write(
    path: &Path,
    bytes: &[u8],
    command: &str,
    exclusive: bool,
    created_parents: &[PathBuf],
    revalidate: impl Fn() -> Result<(), IpcError>,
) -> Result<(), IpcError> {
    platform::write(
        path,
        bytes,
        command,
        exclusive,
        created_parents,
        revalidate,
        |phase, _| {
            #[cfg(test)]
            if phase == WritePhase::DirectorySync && FAIL_DIRECTORY_SYNC.replace(false) {
                return Err(io::Error::from(io::ErrorKind::StorageFull));
            }
            let _ = phase;
            Ok(())
        },
    )
}

pub(super) fn missing_parents(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut created_entries = Vec::new();
    for parent in path.ancestors().skip(1) {
        match std::fs::metadata(parent) {
            Ok(_) => {
                if !created_entries.is_empty() {
                    created_entries.push(parent.to_owned());
                }
                return Ok(created_entries);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                created_entries.push(parent.to_owned());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(created_entries)
}

#[cfg(unix)]
mod unix {
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io::{self, Write};
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    use rustix::fs::{self as native, AtFlags, FileType, Mode, OFlags, RenameFlags, Stat};

    use super::super::stale_staging;
    use super::super::{
        fs_caller_error, fs_incompatible_error, IpcError, MT_FS_DESTINATION_EXISTS,
    };

    #[cfg(test)]
    pub(super) fn directory_for_test(path: &Path) -> File {
        directory(path).unwrap()
    }

    fn directory(path: &Path) -> io::Result<File> {
        Ok(native::open(
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?
        .into())
    }

    fn same_entry(a: &Stat, b: &Stat) -> bool {
        a.st_dev == b.st_dev && a.st_ino == b.st_ino
    }

    fn entry(parent: &File, name: &OsStr) -> io::Result<Option<Stat>> {
        match native::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => Ok(Some(stat)),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn named(parent: &File, name: &OsStr) -> rustix::io::Result<Option<Stat>> {
        match native::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => Ok(Some(stat)),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn exclusive_rename(parent: &File, staged: &str, name: &OsStr) -> rustix::io::Result<()> {
        #[cfg(test)]
        if super::REFUSE_EXCLUSIVE_RENAME.replace(false) {
            return Err(rustix::io::Errno::NOTSUP);
        }
        native::renameat_with(parent, staged, parent, name, RenameFlags::NOREPLACE)
    }

    // START_CONTRACT: publish_new
    //   PURPOSE: Publish a staged file under a name that must not replace another entry.
    //   INPUTS: held parent directory, staged entry name, destination name.
    //   OUTPUTS: Ok after publication; EEXIST when any entry already owns the name.
    //   SIDE_EFFECTS: Where the volume cannot rename exclusively (exFAT on macOS, some
    //     network mounts), reserves the name with an exclusive create and replaces only
    //     that verified reservation (owner decision 2026-12-10). A failed fallback removes
    //     its own reservation, including when the reservation cannot be examined.
    // END_CONTRACT: publish_new
    fn publish_new(parent: &File, staged: &str, name: &OsStr) -> rustix::io::Result<()> {
        let unsupported = match exclusive_rename(parent, staged, name) {
            Err(
                error @ (rustix::io::Errno::NOTSUP
                | rustix::io::Errno::INVAL
                | rustix::io::Errno::NOSYS),
            ) => error,
            result => return result,
        };
        safe_eprintln!("[FsCmd][write][BLOCK_EXCLUSIVE_RENAME_UNSUPPORTED reason={unsupported}]");
        let reservation = native::openat(
            parent,
            name,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?;
        #[cfg(test)]
        let failing = super::FAIL_RESERVATION_CHECK.replace(0);
        #[cfg(not(test))]
        let failing = 0;
        let reserved = match native::fstat(&reservation) {
            Ok(_) if failing == 1 => Err(rustix::io::Errno::IO),
            result => result,
        };
        let reserved = match reserved {
            Ok(stat) => stat,
            Err(error) => {
                // The exclusive create made this empty entry a moment ago.
                let _ = native::unlinkat(parent, name, AtFlags::empty());
                return Err(error);
            }
        };
        let current = match named(parent, name) {
            Ok(_) if failing == 2 => Err(rustix::io::Errno::IO),
            result => result,
        };
        let published = match current {
            Ok(Some(current)) if same_entry(&current, &reserved) => {
                native::renameat(parent, staged, parent, name)
            }
            Ok(_) => Err(rustix::io::Errno::EXIST),
            Err(error) => Err(error),
        };
        if published.is_err()
            && named(parent, name).ok().flatten().is_some_and(|current| same_entry(&current, &reserved))
        {
            let _ = native::unlinkat(parent, name, AtFlags::empty());
        }
        published
    }

    struct Staging<'a> {
        parent: &'a File,
        name: String,
        file: File,
        published: bool,
    }

    impl Staging<'_> {
        fn new(parent: &File, mode: Mode) -> io::Result<Staging<'_>> {
            for _ in 0..8 {
                let name = format!(".mark-write-{:032x}.tmp", rand::random::<u128>());
                match native::openat(
                    parent,
                    name.as_str(),
                    OFlags::WRONLY
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    mode,
                ) {
                    Ok(file) => {
                        return Ok(Staging {
                            parent,
                            name,
                            file: file.into(),
                            published: false,
                        })
                    }
                    Err(rustix::io::Errno::EXIST) => continue,
                    Err(error) => return Err(error.into()),
                }
            }
            Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "No available temporary document name",
            ))
        }

        fn owns_name(&self) -> bool {
            matches!(
                (native::fstat(&self.file), entry(self.parent, self.name.as_ref())),
                (Ok(held), Ok(Some(named))) if same_entry(&held, &named),
            )
        }
    }

    impl Drop for Staging<'_> {
        fn drop(&mut self) {
            if !self.published && self.owns_name() {
                if let Err(error) =
                    native::unlinkat(self.parent, self.name.as_str(), AtFlags::empty())
                {
                    safe_eprintln!("[FsCmd][write][BLOCK_STAGING_CLEANUP_FAILED reason={error}]");
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn copy_permissions(source: &File, stage: &File, _: &Stat) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        // SAFETY: Both descriptors remain owned for the duration of the metadata copy.
        // The null state is supported by fcopyfile and no contents are copied.
        let result = unsafe {
            libc::fcopyfile(
                source.as_raw_fd(),
                stage.as_raw_fd(),
                std::ptr::null_mut(),
                libc::COPYFILE_SECURITY | libc::COPYFILE_XATTR,
            )
        };
        if result == 0 {
            return Ok(());
        }
        // Extended attributes are kept where the volume accepts them; the
        // required permission metadata alone decides whether saving proceeds.
        let attributes = io::Error::last_os_error();
        // SAFETY: as above.
        let result = unsafe {
            libc::fcopyfile(
                source.as_raw_fd(),
                stage.as_raw_fd(),
                std::ptr::null_mut(),
                libc::COPYFILE_SECURITY,
            )
        };
        if result == 0 {
            safe_eprintln!("[FsCmd][write][BLOCK_XATTR_COPY_SKIPPED reason={attributes}]");
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    // A replacement whose owner or group cannot be restored is an incompatible
    // destination. Volumes with synthetic ownership (vfat, exFAT, drvfs) give the
    // new file the same owner and never reach this refusal.
    #[cfg(target_os = "linux")]
    #[derive(Debug)]
    struct OwnerNotPreservable;

    #[cfg(target_os = "linux")]
    impl std::fmt::Display for OwnerNotPreservable {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("Atomic saving cannot keep the document owner")
        }
    }

    #[cfg(target_os = "linux")]
    impl std::error::Error for OwnerNotPreservable {}

    #[cfg(target_os = "linux")]
    fn copy_permissions(source: &File, stage: &File, original: &Stat) -> io::Result<()> {
        let created = native::fstat(stage)?;
        if created.st_uid != original.st_uid || created.st_gid != original.st_gid {
            std::os::unix::fs::fchown(stage, Some(original.st_uid), Some(original.st_gid))
                .map_err(|error| match error.kind() {
                    io::ErrorKind::PermissionDenied => io::Error::other(OwnerNotPreservable),
                    _ => error,
                })?;
        }
        let permissions = Mode::from_bits_truncate(original.st_mode);
        if Mode::from_bits_truncate(created.st_mode) != permissions {
            native::fchmod(stage, permissions)?;
        }
        let acl = "system.posix_acl_access";
        match native::fgetxattr(source, acl, &mut [] as &mut [u8]) {
            Ok(length) => {
                let mut value = vec![0; length];
                let size = native::fgetxattr(source, acl, value.as_mut_slice())?;
                native::fsetxattr(stage, acl, &value[..size], native::XattrFlags::empty())?;
            }
            Err(rustix::io::Errno::NODATA) => match native::fremovexattr(stage, acl) {
                Ok(()) | Err(rustix::io::Errno::NODATA) => {}
                Err(error) => return Err(error.into()),
            },
            Err(rustix::io::Errno::NOTSUP) => {}
            Err(error) => return Err(error.into()),
        }
        copy_user_attributes(source, stage);
        Ok(())
    }

    // Best effort, like the in-place writes before atomic saving: user.*
    // attributes follow the document; other namespaces stay with the system.
    #[cfg(target_os = "linux")]
    fn copy_user_attributes(source: &File, stage: &File) {
        let mut names = vec![0; 64 * 1024];
        let Ok(size) = native::flistxattr(source, names.as_mut_slice()) else { return };
        for raw in names[..size].split(|byte| *byte == 0).filter(|raw| raw.starts_with(b"user.")) {
            let Ok(name) = std::ffi::CString::new(raw) else { continue };
            let mut value = vec![0; 64 * 1024];
            let copied = native::fgetxattr(source, name.as_c_str(), value.as_mut_slice())
                .and_then(|length| {
                    native::fsetxattr(stage, name.as_c_str(), &value[..length], native::XattrFlags::empty())
                });
            if let Err(error) = copied {
                safe_eprintln!("[FsCmd][write][BLOCK_XATTR_COPY_SKIPPED reason={error}]");
            }
        }
    }

    // START_CONTRACT: sweep_stale_staging
    //   PURPOSE: Remove staging files abandoned by a crashed save from the directory a save just wrote into.
    //   INPUTS: the held parent directory and its pinned identity.
    //   SIDE_EFFECTS: Unlinks only entries accepted by stale_staging::eligible through a no-follow
    //     lookup and a second check on the opened object. Runs once per directory per process,
    //     examines and removes a bounded number of entries and never reports an error.
    // END_CONTRACT: sweep_stale_staging
    pub(super) fn sweep_stale_staging(parent: &File, pinned: &Stat) {
        if !stale_staging::first_visit((pinned.st_dev as u64, pinned.st_ino as u64)) {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs() as i64);
        #[cfg(test)]
        let now = now + super::SWEEP_CLOCK_SKEW.get();
        let (examined, removed) = sweep_directory(parent, now);
        if removed > 0 {
            safe_eprintln!(
                "[FsCmd][write][BLOCK_STALE_STAGING_REMOVED removed={removed} examined={examined}]"
            );
        }
    }

    fn staging_facts(stat: &Stat, now: i64) -> stale_staging::Facts {
        let newest = (stat.st_mtime as i64).max(stat.st_ctime as i64);
        stale_staging::Facts {
            regular: FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile,
            links: stat.st_nlink as u64,
            owned_by_user: stat.st_uid == rustix::process::geteuid().as_raw(),
            newest_age_secs: now - newest,
        }
    }

    // Returns (entries examined, files removed).
    pub(super) fn sweep_directory(parent: &File, now: i64) -> (usize, usize) {
        let mut names = Vec::new();
        let mut examined = 0;
        let Ok(listing) = native::Dir::read_from(parent) else {
            return (0, 0);
        };
        for item in listing {
            let Ok(item) = item else { break };
            if examined >= stale_staging::MAX_EXAMINED {
                break;
            }
            examined += 1;
            if stale_staging::is_staging_name(item.file_name().to_bytes()) {
                names.push(item.file_name().to_owned());
            }
        }
        let mut removed = 0;
        for name in names {
            if removed >= stale_staging::MAX_REMOVED {
                break;
            }
            let Ok(stat) = native::statat(parent, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW) else {
                continue;
            };
            if !stale_staging::eligible(staging_facts(&stat, now)) {
                continue;
            }
            // Re-check the opened object, so a name swapped after the lookup is not removed.
            let Ok(held) = native::openat(
                parent,
                name.as_c_str(),
                OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            ) else {
                continue;
            };
            let Ok(opened) = native::fstat(&held) else {
                continue;
            };
            if !same_entry(&opened, &stat) || !stale_staging::eligible(staging_facts(&opened, now)) {
                continue;
            }
            match native::unlinkat(parent, name.as_c_str(), AtFlags::empty()) {
                Ok(()) => removed += 1,
                Err(error) => {
                    safe_eprintln!("[FsCmd][write][BLOCK_STALE_STAGING_SKIPPED reason={error}]");
                }
            }
        }
        (examined, removed)
    }

    pub(super) fn write(
        path: &Path,
        bytes: &[u8],
        command: &str,
        exclusive: bool,
        created_parents: &[PathBuf],
        revalidate: impl Fn() -> Result<(), IpcError>,
        mut checkpoint: impl FnMut(super::WritePhase, Option<&mut File>) -> io::Result<()>,
    ) -> Result<(), IpcError> {
        let io_error = |error| IpcError::from_write_io(command, error);
        let parent_path = path
            .parent()
            .ok_or_else(|| fs_caller_error(command, "Document has no parent directory"))?;
        let name = path
            .file_name()
            .ok_or_else(|| fs_caller_error(command, "Document has no file name"))?;
        #[cfg(all(test, target_os = "macos"))]
        if super::super::atomic_write::FORCE_SANDBOX_ROUTE.replace(false) {
            return sandboxed::write(path, bytes, command, exclusive, &revalidate);
        }
        let parent = match directory(parent_path) {
            Ok(parent) => parent,
            Err(error) => {
                #[cfg(target_os = "macos")]
                if sandboxed::applies(&error) {
                    return sandboxed::write(path, bytes, command, exclusive, &revalidate);
                }
                let searchable = native::access(
                    parent_path,
                    native::Access::WRITE_OK | native::Access::EXEC_OK,
                )
                .is_ok();
                return Err(
                    if error.raw_os_error() == Some(rustix::io::Errno::ACCESS.raw_os_error())
                        && searchable
                    {
                        fs_incompatible_error(
                            command,
                            "Atomic saving needs read access to the document folder",
                        )
                    } else {
                        io_error(error)
                    },
                );
            }
        };
        let ancestors = created_parents
            .iter()
            .filter(|item| item.as_path() != parent_path)
            .map(|item| directory(item))
            .collect::<io::Result<Vec<_>>>()
            .map_err(io_error)?;
        let pinned = native::fstat(&parent).map_err(|e| io_error(e.into()))?;
        let check_directory = || {
            revalidate()?;
            let current = std::fs::symlink_metadata(parent_path).map_err(io_error)?;
            if current.dev() != pinned.st_dev as u64
                || current.ino() != pinned.st_ino as u64
                || !current.is_dir()
            {
                return Err(fs_caller_error(
                    command,
                    "The document directory changed during save",
                ));
            }
            Ok(())
        };
        let name_occupied = || {
            let mut error = io_error(io::Error::from(io::ErrorKind::AlreadyExists));
            error.code = MT_FS_DESTINATION_EXISTS.into();
            error
        };
        check_directory()?;
        let original = entry(&parent, name).map_err(io_error)?;
        if exclusive && original.is_some() {
            return Err(name_occupied());
        }
        let previous = if let Some(expected) = original {
            if FileType::from_raw_mode(expected.st_mode) != FileType::RegularFile {
                return Err(if FileType::from_raw_mode(expected.st_mode) == FileType::Directory {
                    IpcError::target_is_directory(command, path)
                } else {
                    IpcError::not_regular_file(command, path)
                });
            }
            if expected.st_nlink > 1 {
                return Err(fs_incompatible_error(
                    command,
                    crate::m013b::error::HARD_LINK_REFUSAL,
                ));
            }
            let target: File = native::openat(
                &parent,
                name,
                OFlags::WRONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| io_error(e.into()))?
            .into();
            let opened = native::fstat(&target).map_err(|e| io_error(e.into()))?;
            if !same_entry(&opened, &expected) {
                return Err(fs_caller_error(command, "The document changed during save"));
            }
            Some((target, opened))
        } else {
            None
        };

        let mode = if previous.is_some() {
            Mode::RUSR | Mode::WUSR
        } else {
            Mode::from_bits_truncate(0o666)
        };
        checkpoint(super::WritePhase::StageCreate, None).map_err(io_error)?;
        let mut staged = match Staging::new(&parent, mode) {
            Ok(staged) => staged,
            Err(error) => {
                #[cfg(target_os = "macos")]
                if sandboxed::applies(&error) {
                    drop(previous);
                    return sandboxed::write(path, bytes, command, exclusive, &revalidate);
                }
                return Err(io_error(error));
            }
        };
        checkpoint(super::WritePhase::StageWrite, Some(&mut staged.file)).map_err(io_error)?;
        staged.file.write_all(bytes).map_err(io_error)?;
        if let Some((target, original)) = &previous {
            copy_permissions(target, &staged.file, original).map_err(|error| {
                #[cfg(target_os = "linux")]
                if error.get_ref().is_some_and(|inner| inner.is::<OwnerNotPreservable>()) {
                    return fs_incompatible_error(command, &error.to_string());
                }
                io_error(error)
            })?;
        }
        checkpoint(super::WritePhase::StageSync, Some(&mut staged.file)).map_err(io_error)?;
        staged.file.sync_all().map_err(io_error)?;
        check_directory()?;
        if !staged.owns_name() {
            return Err(fs_caller_error(
                command,
                "The temporary document identity changed during save",
            ));
        }
        checkpoint(super::WritePhase::Publish, None).map_err(io_error)?;
        let publication = if let Some((_, expected)) = &previous {
            let current = entry(&parent, name).map_err(io_error)?;
            if !current.is_some_and(|current| same_entry(&current, expected)) {
                return Err(fs_caller_error(command, "The document changed during save"));
            }
            native::renameat(&parent, staged.name.as_str(), &parent, name)
        } else {
            publish_new(&parent, staged.name.as_str(), name)
        };
        publication.map_err(|error| {
            if exclusive && error == rustix::io::Errno::EXIST {
                name_occupied()
            } else {
                io_error(error.into())
            }
        })?;
        staged.published = true;
        checkpoint(super::WritePhase::DirectorySync, None)
            .map_err(|source| IpcError::uncertain_write_durability(command, source))?;
        for affected in std::iter::once(&parent).chain(&ancestors) {
            affected
                .sync_all()
                .map_err(|source| IpcError::uncertain_write_durability(command, source))?;
        }
        // The save is acknowledged; abandoned staging files are removed on a best-effort basis.
        sweep_stale_staging(&parent, &pinned);
        Ok(())
    }

    // START_BLOCK_SANDBOX_REPLACEMENT_ROUTE
    // A single-file App Sandbox grant covers neither the parent directory nor a
    // sibling temporary file. The route stages in the system item-replacement
    // directory for the destination, which the sandbox allows, and swaps the
    // item with NSFileManager the way document-based apps do.
    #[cfg(target_os = "macos")]
    mod sandboxed {
        use super::*;
        use cocoa::base::{id, nil, BOOL, NO, YES};
        use objc::{class, msg_send, sel, sel_impl};
        use std::ffi::{CStr, OsString};
        use std::os::unix::ffi::OsStringExt;
        use std::os::unix::fs::OpenOptionsExt;

        const NS_ITEM_REPLACEMENT_DIRECTORY: u64 = 99;
        const NS_USER_DOMAIN_MASK: u64 = 1;

        /// Sandboxed processes carry their container id in the environment.
        fn sandboxed() -> bool {
            std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
        }

        pub(super) fn applies(error: &io::Error) -> bool {
            matches!(
                error.raw_os_error(),
                Some(code) if code == libc::EPERM || code == libc::EACCES
            ) && sandboxed()
        }

        unsafe fn text(value: id) -> String {
            if value == nil {
                return String::new();
            }
            let bytes: *const std::os::raw::c_char = msg_send![value, UTF8String];
            if bytes.is_null() {
                String::new()
            } else {
                CStr::from_ptr(bytes).to_string_lossy().into_owned()
            }
        }

        unsafe fn describe(error: id) -> io::Error {
            if error == nil {
                return io::Error::other("The system could not replace the document");
            }
            let description: id = msg_send![error, localizedDescription];
            io::Error::other(text(description))
        }

        unsafe fn file_url(path: &Path) -> id {
            let bytes = path.as_os_str().to_owned().into_vec();
            let string: id = msg_send![class!(NSString), alloc];
            let string: id = msg_send![string, initWithBytes: bytes.as_ptr()
                                               length: bytes.len()
                                               encoding: 4u64];
            let url: id = msg_send![class!(NSURL), fileURLWithPath: string];
            let _: () = msg_send![string, release];
            url
        }

        /// Removes the private replacement directory on every exit.
        struct Scratch {
            file: PathBuf,
            directory: PathBuf,
        }

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.file);
                if let Err(error) = std::fs::remove_dir(&self.directory) {
                    if error.kind() != io::ErrorKind::NotFound {
                        safe_eprintln!("[FsCmd][write][BLOCK_STAGING_CLEANUP_FAILED reason={error}]");
                    }
                }
            }
        }

        fn replacement_directory(path: &Path) -> io::Result<PathBuf> {
            // SAFETY: Foundation calls on valid objects inside an autorelease pool.
            unsafe {
                let manager: id = msg_send![class!(NSFileManager), defaultManager];
                let url = file_url(path);
                let mut error: id = nil;
                let directory: id = msg_send![manager,
                    URLForDirectory: NS_ITEM_REPLACEMENT_DIRECTORY
                    inDomain: NS_USER_DOMAIN_MASK
                    appropriateForURL: url
                    create: YES
                    error: &mut error];
                if directory == nil {
                    return Err(describe(error));
                }
                let path: id = msg_send![directory, path];
                Ok(PathBuf::from(OsString::from_vec(text(path).into_bytes())))
            }
        }

        fn replace_item(path: &Path, staged: &Path) -> io::Result<()> {
            // SAFETY: as above; both URLs outlive the call.
            unsafe {
                let manager: id = msg_send![class!(NSFileManager), defaultManager];
                let (target, source) = (file_url(path), file_url(staged));
                let mut error: id = nil;
                let done: BOOL = msg_send![manager,
                    replaceItemAtURL: target
                    withItemAtURL: source
                    backupItemName: nil
                    options: 0u64
                    resultingItemURL: nil
                    error: &mut error];
                if done == NO {
                    Err(describe(error))
                } else {
                    Ok(())
                }
            }
        }

        pub(super) fn write(
            path: &Path,
            bytes: &[u8],
            command: &str,
            exclusive: bool,
            revalidate: &impl Fn() -> Result<(), IpcError>,
        ) -> Result<(), IpcError> {
            let io_error = |error| IpcError::from_write_io(command, error);
            let name_occupied = || {
                let mut error = io_error(io::Error::from(io::ErrorKind::AlreadyExists));
                error.code = MT_FS_DESTINATION_EXISTS.into();
                error
            };
            revalidate()?;
            let original = match std::fs::symlink_metadata(path) {
                Ok(metadata) => Some(metadata),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(io_error(error)),
            };
            let Some(original) = original else {
                return create_new(path, bytes, command, &name_occupied, exclusive);
            };
            if exclusive {
                return Err(name_occupied());
            }
            if !original.file_type().is_file() {
                return Err(if original.file_type().is_dir() {
                    IpcError::target_is_directory(command, path)
                } else {
                    IpcError::not_regular_file(command, path)
                });
            }
            if original.nlink() > 1 {
                return Err(fs_incompatible_error(
                    command,
                    crate::m013b::error::HARD_LINK_REFUSAL,
                ));
            }
            let file_name = path
                .file_name()
                .ok_or_else(|| fs_caller_error(command, "Document has no file name"))?;
            objc::rc::autoreleasepool(|| {
                let directory = replacement_directory(path).map_err(io_error)?;
                let staged = directory.join(file_name);
                let scratch = Scratch { file: staged.clone(), directory };
                let mut stage = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                    .mode(0o600)
                    .open(&staged)
                    .map_err(io_error)?;
                stage.write_all(bytes).map_err(io_error)?;
                let target = File::open(path).map_err(io_error)?;
                let opened = native::fstat(&target).map_err(|e| io_error(e.into()))?;
                if opened.st_dev as u64 != original.dev() || opened.st_ino as u64 != original.ino() {
                    return Err(fs_caller_error(command, "The document changed during save"));
                }
                copy_permissions(&target, &stage, &opened).map_err(io_error)?;
                stage.sync_all().map_err(io_error)?;
                drop(stage);
                revalidate()?;
                replace_item(path, &staged).map_err(io_error)?;
                drop(scratch);
                File::open(path)
                    .and_then(|file| file.sync_all())
                    .map_err(|source| IpcError::uncertain_write_durability(command, source))
            })
        }

        // A destination that does not exist yet is created by the sandbox grant
        // that named it (Save As); no sibling is needed.
        fn create_new(
            path: &Path,
            bytes: &[u8],
            command: &str,
            name_occupied: &impl Fn() -> IpcError,
            exclusive: bool,
        ) -> Result<(), IpcError> {
            let io_error = |error| IpcError::from_write_io(command, error);
            let mut file = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .mode(0o666)
                .open(path)
            {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(if exclusive {
                        name_occupied()
                    } else {
                        fs_caller_error(command, "The document changed during save")
                    })
                }
                Err(error) => return Err(io_error(error)),
            };
            let written = file.write_all(bytes).and_then(|()| file.sync_all());
            drop(file);
            if let Err(error) = written {
                let _ = std::fs::remove_file(path);
                return Err(io_error(error));
            }
            Ok(())
        }
    }
    // END_BLOCK_SANDBOX_REPLACEMENT_ROUTE

    #[cfg(test)]
    mod tests {
        use super::super::write;
        use super::*;
        use std::{cell::Cell, fs};

        #[test]
        fn atomic_document_write_cleans_the_staging_file_in_the_original_directory() {
            let sandbox = tempfile::tempdir().unwrap();
            let parent = sandbox.path().join("selected");
            let held_directory = sandbox.path().join("relocated");
            fs::create_dir(&parent).unwrap();
            let document = parent.join("document.md");
            fs::write(&document, b"previous").unwrap();
            let checks = Cell::new(0);
            let error = write(&document, b"replacement", "write", false, &[], || {
                checks.set(checks.get() + 1);
                if checks.get() == 2 {
                    fs::rename(&parent, &held_directory).unwrap();
                    fs::create_dir(&parent).unwrap();
                    fs::write(&document, b"unrelated").unwrap();
                }
                Ok(())
            })
            .unwrap_err();
            assert_eq!(error.code, crate::m013b::error::MT_FS_PATH_DENIED);
            assert_eq!(
                fs::read(held_directory.join("document.md")).unwrap(),
                b"previous"
            );
            assert_eq!(fs::read(document).unwrap(), b"unrelated");
            assert_eq!(fs::read_dir(&held_directory).unwrap().count(), 1);
            assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn atomic_document_write_sandbox_route_replaces_an_existing_file() {
            use std::os::unix::fs::PermissionsExt;
            let sandbox = tempfile::tempdir().unwrap();
            let document = sandbox.path().join("document.md");
            fs::write(&document, b"previous").unwrap();
            fs::set_permissions(&document, fs::Permissions::from_mode(0o640)).unwrap();
            super::super::super::atomic_write::force_next_sandbox_route();
            write(&document, b"replacement", "write", false, &[], || Ok(())).unwrap();
            assert_eq!(fs::read(&document).unwrap(), b"replacement");
            assert_eq!(fs::metadata(&document).unwrap().permissions().mode() & 0o777, 0o640);
            assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
        }

        // Manual native check: run the test binary inside an App Sandbox process that holds a
        // single-file grant, with MARK_TEST_SANDBOX_FILE naming the granted document.
        #[cfg(target_os = "macos")]
        #[test]
        #[ignore]
        fn atomic_document_write_saves_under_a_single_file_sandbox_grant() {
            let document = std::path::PathBuf::from(std::env::var("MARK_TEST_SANDBOX_FILE").unwrap());
            write(&document, b"saved under a single-file grant", "write", false, &[], || Ok(())).unwrap();
            assert_eq!(fs::read(&document).unwrap(), b"saved under a single-file grant");
            let siblings = fs::read_dir(document.parent().unwrap()).map(|dir| dir.count());
            assert!(siblings.is_err() || siblings.unwrap() >= 1);
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn atomic_document_write_sandbox_route_creates_and_honors_exclusive_create() {
            let sandbox = tempfile::tempdir().unwrap();
            let document = sandbox.path().join("new.md");
            super::super::super::atomic_write::force_next_sandbox_route();
            write(&document, b"fresh", "write", true, &[], || Ok(())).unwrap();
            assert_eq!(fs::read(&document).unwrap(), b"fresh");
            super::super::super::atomic_write::force_next_sandbox_route();
            let error = write(&document, b"other", "write", true, &[], || Ok(())).unwrap_err();
            assert_eq!(error.code, super::super::super::MT_FS_DESTINATION_EXISTS);
            assert_eq!(fs::read(&document).unwrap(), b"fresh");
            assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn atomic_document_write_sandbox_route_keeps_the_original_when_publication_is_refused() {
            let sandbox = tempfile::tempdir().unwrap();
            let document = sandbox.path().join("document.md");
            fs::write(&document, b"previous").unwrap();
            let checks = Cell::new(0);
            super::super::super::atomic_write::force_next_sandbox_route();
            let error = write(&document, b"replacement", "write", false, &[], || {
                checks.set(checks.get() + 1);
                if checks.get() == 2 {
                    return Err(fs_caller_error("write", "The resolved document path changed during save"));
                }
                Ok(())
            })
            .unwrap_err();
            assert_eq!(error.code, crate::m013b::error::MT_FS_PATH_DENIED);
            assert_eq!(fs::read(&document).unwrap(), b"previous");
            assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
        }

        #[test]
        fn atomic_document_write_reserves_the_name_when_exclusive_rename_is_unsupported() {
            for exclusive in [true, false] {
                let sandbox = tempfile::tempdir().unwrap();
                let document = sandbox.path().join("new.md");
                super::super::refuse_next_exclusive_rename();
                write(&document, b"brand new", "write", exclusive, &[], || Ok(())).unwrap();
                assert_eq!(fs::read(&document).unwrap(), b"brand new");
                assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
            }
        }

        #[test]
        fn atomic_document_write_removes_its_reservation_when_the_check_fails() {
            for step in [1, 2] {
                let sandbox = tempfile::tempdir().unwrap();
                let document = sandbox.path().join("new.md");
                super::super::refuse_next_exclusive_rename();
                super::super::fail_next_reservation_check(step);
                let error = write(&document, b"brand new", "write", true, &[], || Ok(())).unwrap_err();
                assert_ne!(error.code, crate::m013b::fs::MT_FS_DESTINATION_EXISTS, "step {step}");
                assert!(!document.exists(), "step {step} left the empty reservation behind");
                assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 0, "step {step}");
            }
        }

        #[test]
        fn atomic_document_write_keeps_a_winner_when_exclusive_rename_is_unsupported() {
            let sandbox = tempfile::tempdir().unwrap();
            let document = sandbox.path().join("new.md");
            let checks = Cell::new(0);
            super::super::refuse_next_exclusive_rename();
            let error = write(&document, b"second attempt", "write", true, &[], || {
                checks.set(checks.get() + 1);
                if checks.get() == 2 {
                    fs::write(&document, b"winning bytes").unwrap();
                }
                Ok(())
            })
            .unwrap_err();
            assert_eq!(error.code, crate::m013b::fs::MT_FS_DESTINATION_EXISTS);
            assert_eq!(fs::read(&document).unwrap(), b"winning bytes");
            assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
        }

        #[test]
        fn atomic_document_write_keeps_extended_attributes() {
            let sandbox = tempfile::tempdir().unwrap();
            let document = sandbox.path().join("tagged.md");
            fs::write(&document, b"previous").unwrap();
            let name = if cfg!(target_os = "macos") { "com.apple.test.marker" } else { "user.test.marker" };
            if let Err(error) = native::setxattr(&document, name, b"keep", native::XattrFlags::empty()) {
                assert_eq!(error, rustix::io::Errno::NOTSUP, "{error}");
                return;
            }
            write(&document, b"replacement", "write", false, &[], || Ok(())).unwrap();
            let mut value = [0u8; 16];
            let size = native::getxattr(&document, name, &mut value[..]).unwrap();
            assert_eq!(&value[..size], b"keep");
            assert_eq!(fs::read(&document).unwrap(), b"replacement");
        }

        #[test]
        fn atomic_document_write_reports_hard_links_as_incompatible() {
            let sandbox = tempfile::tempdir().unwrap();
            let document = sandbox.path().join("linked.md");
            fs::write(&document, b"previous").unwrap();
            fs::hard_link(&document, sandbox.path().join("alias.md")).unwrap();
            let error = write(&document, b"replacement", "write", false, &[], || Ok(())).unwrap_err();
            assert_eq!(error.code, crate::m013b::fs::MT_FS_INCOMPATIBLE_DESTINATION);
            assert_eq!(fs::read(&document).unwrap(), b"previous");
            assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 2);
        }

        #[test]
        fn atomic_document_write_reports_an_unreadable_folder_as_incompatible() {
            use std::os::unix::fs::PermissionsExt;
            if rustix::process::geteuid().is_root() {
                return;
            }
            let sandbox = tempfile::tempdir().unwrap();
            let folder = sandbox.path().join("drop-box");
            fs::create_dir(&folder).unwrap();
            let document = folder.join("document.md");
            fs::write(&document, b"previous").unwrap();
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o300)).unwrap();
            let result = write(&document, b"replacement", "write", false, &[], || Ok(()));
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(result.unwrap_err().code, crate::m013b::fs::MT_FS_INCOMPATIBLE_DESTINATION);
            assert_eq!(fs::read(&document).unwrap(), b"previous");
            assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        }

        // Manual native check as an ordinary user on a writable file owned by
        // another user: `MARK_TEST_FOREIGN_FILE=<path> cargo test -- --ignored foreign_owner`.
        #[cfg(target_os = "linux")]
        #[test]
        #[ignore]
        fn atomic_document_write_refuses_a_foreign_owner_before_replacement() {
            let document = std::path::PathBuf::from(std::env::var_os("MARK_TEST_FOREIGN_FILE").unwrap());
            let before = fs::read(&document).unwrap();
            let error = write(&document, b"replacement", "write", false, &[], || Ok(())).unwrap_err();
            assert_eq!(error.code, crate::m013b::fs::MT_FS_INCOMPATIBLE_DESTINATION);
            assert_eq!(fs::read(&document).unwrap(), before);
            let staging = fs::read_dir(document.parent().unwrap())
                .unwrap()
                .filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().starts_with(".mark-write-"))
                .count();
            assert_eq!(staging, 0);
        }

        // Manual native check (needs hdiutil): `cargo test -- --ignored exfat`.
        #[cfg(target_os = "macos")]
        #[test]
        #[ignore]
        fn atomic_document_write_creates_and_replaces_files_on_exfat() {
            use std::process::Command;
            let sandbox = tempfile::tempdir().unwrap();
            let image = sandbox.path().join("volume.dmg");
            let mount = sandbox.path().join("volume");
            fs::create_dir(&mount).unwrap();
            let run = |args: &[&std::ffi::OsStr]| {
                assert!(Command::new("hdiutil").args(args).status().unwrap().success(), "{args:?}");
            };
            run(&["create".as_ref(), "-size".as_ref(), "32m".as_ref(), "-fs".as_ref(), "ExFAT".as_ref(),
                "-volname".as_ref(), "MarkExFAT".as_ref(), image.as_os_str()]);
            run(&["attach".as_ref(), "-nobrowse".as_ref(), "-mountpoint".as_ref(), mount.as_os_str(), image.as_os_str()]);
            let document = mount.join("new.md");
            let created = write(&document, b"brand new", "write", true, &[], || Ok(()));
            let replaced = created.as_ref().ok().map(|()| write(&document, b"second", "write", false, &[], || Ok(())));
            let contents = fs::read(&document);
            let staging = fs::read_dir(&mount).map(|entries| {
                entries.filter(|entry| {
                    entry.as_ref().unwrap().file_name().to_string_lossy().starts_with(".mark-write-")
                }).count()
            });
            run(&["detach".as_ref(), mount.as_os_str()]);
            created.unwrap();
            replaced.unwrap().unwrap();
            assert_eq!(contents.unwrap(), b"second");
            assert_eq!(staging.unwrap(), 0);
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsString;
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Write};
    use std::mem::{offset_of, size_of};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::ptr::{self, null_mut};

    use windows_sys::Win32::Foundation::{
        ERROR_HANDLE_EOF, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED,
        GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::{self, Authorization, ACL, PSID};
    use windows_sys::Win32::Storage::FileSystem as native;

    use super::super::stale_staging;
    use super::super::{
        fs_caller_error, fs_incompatible_error, IpcError, MT_FS_DESTINATION_EXISTS,
    };

    const SHARED: u32 = native::FILE_SHARE_READ | native::FILE_SHARE_WRITE;
    const SECURITY: u32 = Security::OWNER_SECURITY_INFORMATION
        | Security::GROUP_SECURITY_INFORMATION
        | Security::DACL_SECURITY_INFORMATION;

    fn win32(success: i32) -> io::Result<()> {
        if success == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn directory(path: &Path) -> io::Result<File> {
        let directory = OpenOptions::new()
            .access_mode(GENERIC_WRITE | native::FILE_READ_ATTRIBUTES)
            .share_mode(SHARED)
            .custom_flags(native::FILE_FLAG_BACKUP_SEMANTICS | native::FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let attributes = directory.metadata()?.file_attributes();
        if attributes & (native::FILE_ATTRIBUTE_DIRECTORY | native::FILE_ATTRIBUTE_REPARSE_POINT)
            != native::FILE_ATTRIBUTE_DIRECTORY
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected a regular directory",
            ));
        }
        Ok(directory)
    }

    // START_CONTRACT: file_id
    //   PURPOSE: Identify a held file or directory for same-object comparisons during a save.
    //   OUTPUTS: volume serial and 128-bit file ID; on volumes without 128-bit IDs (FAT,
    //     exFAT, some shares) the volume serial and 64-bit file index, which stay stable
    //     for the unrenamed objects compared here.
    // END_CONTRACT: file_id
    fn file_id(file: &File) -> io::Result<(u64, [u8; 16])> {
        let mut id = native::FILE_ID_INFO::default();
        // SAFETY: id is writable for exactly the buffer size passed below.
        let extended = win32(unsafe {
            native::GetFileInformationByHandleEx(
                file.as_raw_handle(),
                native::FileIdInfo,
                ptr::from_mut(&mut id).cast(),
                size_of::<native::FILE_ID_INFO>() as u32,
            )
        });
        #[cfg(test)]
        let extended = if super::REFUSE_FILE_ID_INFO.get() {
            Err(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER as i32))
        } else {
            extended
        };
        let Err(unsupported) = extended else {
            return Ok((id.VolumeSerialNumber, id.FileId.Identifier));
        };
        let mut info = native::BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: info is an initialized and writable output structure.
        win32(unsafe { native::GetFileInformationByHandle(file.as_raw_handle(), &mut info) })
            .map_err(|_| unsupported)?;
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        let mut identifier = [0; 16];
        identifier[..8].copy_from_slice(&index.to_le_bytes());
        Ok((u64::from(info.dwVolumeSerialNumber), identifier))
    }

    fn link_count(file: &File) -> io::Result<u32> {
        let mut info = native::BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: info is an initialized and writable output structure.
        win32(unsafe { native::GetFileInformationByHandle(file.as_raw_handle(), &mut info) })?;
        Ok(info.nNumberOfLinks)
    }

    fn original(path: &Path) -> io::Result<Option<File>> {
        match fs::symlink_metadata(path) {
            Ok(metadata)
                if metadata.is_file()
                    && metadata.file_attributes() & native::FILE_ATTRIBUTE_REPARSE_POINT == 0 => {}
            Ok(metadata) => {
                let kind = if metadata.is_dir() {
                    io::ErrorKind::IsADirectory
                } else {
                    io::ErrorKind::InvalidInput
                };
                return Err(io::Error::new(kind, "Expected a regular file"));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
        let file = OpenOptions::new()
            .access_mode(GENERIC_WRITE | native::READ_CONTROL | native::FILE_READ_ATTRIBUTES)
            .share_mode(SHARED)
            .custom_flags(native::FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.file_attributes() & native::FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected a regular target handle",
            ));
        }
        if link_count(&file)? > 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                crate::m013b::error::HARD_LINK_REFUSAL,
            ));
        }
        Ok(Some(file))
    }

    struct Staging {
        path: PathBuf,
        file: File,
        published: bool,
    }

    impl Staging {
        fn new(parent: &Path) -> io::Result<Self> {
            for _ in 0..8 {
                let path = parent.join(format!(".mark-write-{:032x}.tmp", rand::random::<u128>()));
                match OpenOptions::new()
                    .access_mode(
                        GENERIC_WRITE | native::DELETE | native::READ_CONTROL | native::WRITE_DAC,
                    )
                    .share_mode(SHARED | native::FILE_SHARE_DELETE)
                    .create_new(true)
                    .write(true)
                    .open(&path)
                {
                    Ok(file) => {
                        return Ok(Self {
                            path,
                            file,
                            published: false,
                        })
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                }
            }
            Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "No available temporary document name",
            ))
        }
    }

    impl Drop for Staging {
        fn drop(&mut self) {
            if !self.published {
                let info = native::FILE_DISPOSITION_INFO { DeleteFile: true };
                // SAFETY: The typed buffer is initialized; deleting by handle targets only the owned staging file.
                let result = unsafe {
                    native::SetFileInformationByHandle(
                        self.file.as_raw_handle(),
                        native::FileDispositionInfo,
                        ptr::from_ref(&info).cast(),
                        size_of::<native::FILE_DISPOSITION_INFO>() as u32,
                    )
                };
                if let Err(error) = win32(result) {
                    safe_eprintln!("[FsCmd][write][BLOCK_STAGING_CLEANUP_FAILED reason={error}]");
                }
            }
        }
    }

    fn security_descriptor(file: &File) -> io::Result<Vec<u32>> {
        let mut length = 0;
        // SAFETY: A null zero-length buffer requests the required size without writing a descriptor.
        let result = unsafe {
            Security::GetKernelObjectSecurity(
                file.as_raw_handle(),
                SECURITY,
                null_mut(),
                0,
                &mut length,
            )
        };
        if result != 0 {
            return Err(io::Error::other(
                "Security descriptor query returned no required size",
            ));
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) || length == 0 {
            return Err(error);
        }
        let mut bytes = vec![0u32; (length as usize).div_ceil(size_of::<u32>())];
        // SAFETY: bytes is aligned and has at least length writable bytes.
        win32(unsafe {
            Security::GetKernelObjectSecurity(
                file.as_raw_handle(),
                SECURITY,
                bytes.as_mut_ptr().cast(),
                length,
                &mut length,
            )
        })?;
        Ok(bytes)
    }

    struct Permissions {
        owner: PSID,
        group: PSID,
        dacl: *mut ACL,
        protected: bool,
    }

    fn permissions(descriptor: &mut [u32]) -> io::Result<Permissions> {
        let descriptor = descriptor.as_mut_ptr().cast();
        let mut owner = null_mut();
        let mut group = null_mut();
        let mut dacl = null_mut();
        let mut control = 0;
        let mut revision = 0;
        let mut defaulted = 0;
        let mut present = 0;
        // SAFETY: Descriptor and output storage are valid for each query. Returned pointers
        // borrow the descriptor, which callers retain while comparing and applying permissions.
        unsafe {
            win32(Security::GetSecurityDescriptorOwner(
                descriptor,
                &mut owner,
                &mut defaulted,
            ))?;
            win32(Security::GetSecurityDescriptorGroup(
                descriptor,
                &mut group,
                &mut defaulted,
            ))?;
            win32(Security::GetSecurityDescriptorDacl(
                descriptor,
                &mut present,
                &mut dacl,
                &mut defaulted,
            ))?;
            win32(Security::GetSecurityDescriptorControl(
                descriptor,
                &mut control,
                &mut revision,
            ))?;
        }
        if present == 0 || owner.is_null() || group.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "The existing file security descriptor cannot be copied",
            ));
        }
        Ok(Permissions {
            owner,
            group,
            dacl,
            protected: control & Security::SE_DACL_PROTECTED != 0,
        })
    }

    fn apply_security(source: &File, stage: &File) -> io::Result<()> {
        let mut old = security_descriptor(source)?;
        let mut current = security_descriptor(stage)?;
        if old == current {
            return Ok(());
        }
        let old_permissions = permissions(&mut old)?;
        let new_permissions = permissions(&mut current)?;
        // SAFETY: SIDs point into the corresponding live security descriptors.
        let same_ownership = unsafe {
            Security::EqualSid(old_permissions.owner, new_permissions.owner) != 0
                && Security::EqualSid(old_permissions.group, new_permissions.group) != 0
        };
        if !same_ownership {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Atomic saving cannot retain the existing owner or group",
            ));
        }
        let inheritance = if old_permissions.protected {
            Security::PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            Security::UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        // SAFETY: The ACL pointer belongs to old, which remains live for the complete call.
        let result = unsafe {
            Authorization::SetSecurityInfo(
                stage.as_raw_handle(),
                Authorization::SE_FILE_OBJECT,
                Security::DACL_SECURITY_INFORMATION | inheritance,
                null_mut(),
                null_mut(),
                old_permissions.dacl,
                ptr::null(),
            )
        };
        if result != 0 {
            Err(io::Error::from_raw_os_error(result as i32))
        } else {
            Ok(())
        }
    }

    fn preserve_attributes(source: &File, stage: &File) -> io::Result<()> {
        let original = source.metadata()?;
        let flags = original.file_attributes();
        let storage = native::FILE_ATTRIBUTE_COMPRESSED
            | native::FILE_ATTRIBUTE_ENCRYPTED
            | native::FILE_ATTRIBUTE_SPARSE_FILE
            | native::FILE_ATTRIBUTE_INTEGRITY_STREAM;
        if flags & storage != stage.metadata()?.file_attributes() & storage {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Atomic saving cannot preserve the existing storage attributes",
            ));
        }
        let preserved = flags
            & (native::FILE_ATTRIBUTE_HIDDEN
                | native::FILE_ATTRIBUTE_SYSTEM
                | native::FILE_ATTRIBUTE_NOT_CONTENT_INDEXED
                | native::FILE_ATTRIBUTE_ARCHIVE);
        let info = native::FILE_BASIC_INFO {
            CreationTime: original.creation_time() as i64,
            FileAttributes: if preserved == 0 {
                native::FILE_ATTRIBUTE_NORMAL
            } else {
                preserved
            },
            ..Default::default()
        };
        // SAFETY: info is the correctly sized, initialized FileBasicInfo input.
        win32(unsafe {
            native::SetFileInformationByHandle(
                stage.as_raw_handle(),
                native::FileBasicInfo,
                ptr::from_ref(&info).cast(),
                size_of::<native::FILE_BASIC_INFO>() as u32,
            )
        })
    }

    struct StreamEnumeration(HANDLE);

    impl Drop for StreamEnumeration {
        fn drop(&mut self) {
            // SAFETY: This is the non-invalid search handle returned by FindFirstStreamW.
            unsafe { native::FindClose(self.0) };
        }
    }

    fn copy_streams(source: &Path, stage: &Path) -> io::Result<()> {
        let path: Vec<_> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut data = native::WIN32_FIND_STREAM_DATA::default();
        // SAFETY: path is null terminated; data has the size required by FindStreamInfoStandard.
        let handle = unsafe {
            native::FindFirstStreamW(
                path.as_ptr(),
                native::FindStreamInfoStandard,
                ptr::from_mut(&mut data).cast(),
                0,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let error = io::Error::last_os_error();
            return match error.raw_os_error().map(|code| code as u32) {
                Some(ERROR_HANDLE_EOF | ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED) => Ok(()),
                _ => Err(error),
            };
        }
        let streams = StreamEnumeration(handle);
        loop {
            let length = data
                .cStreamName
                .iter()
                .position(|&unit| unit == 0)
                .ok_or_else(|| io::Error::other("Windows returned an unterminated stream name"))?;
            let suffix = OsString::from_wide(&data.cStreamName[..length]);
            if suffix != "::$DATA" {
                let mut source_stream = source.as_os_str().to_owned();
                source_stream.push(&suffix);
                let mut staged_stream = stage.as_os_str().to_owned();
                staged_stream.push(&suffix);
                let mut from = File::open(source_stream)?;
                let mut to = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(staged_stream)?;
                io::copy(&mut from, &mut to)?;
                to.sync_all()?;
            }
            // SAFETY: streams owns a valid search handle and data is its writable output buffer.
            if unsafe { native::FindNextStreamW(streams.0, ptr::from_mut(&mut data).cast()) } == 0 {
                let error = io::Error::last_os_error();
                return if error.raw_os_error() == Some(ERROR_HANDLE_EOF as i32) {
                    Ok(())
                } else {
                    Err(error)
                };
            }
        }
    }

    fn rename_staged(file: &File, path: &Path, replace: bool) -> io::Result<()> {
        let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let length = offset_of!(native::FILE_RENAME_INFO, FileName) + name.len() * size_of::<u16>();
        let length = length.max(size_of::<native::FILE_RENAME_INFO>());
        let mut buffer = vec![0usize; length.div_ceil(size_of::<usize>())];
        let info: *mut native::FILE_RENAME_INFO = buffer.as_mut_ptr().cast();
        // SAFETY: buffer is aligned for FILE_RENAME_INFO and is sized for its variable-length name.
        // The filename is a null-terminated absolute path in the validated, held parent.
        unsafe {
            (*info).Anonymous.ReplaceIfExists = replace;
            (*info).FileNameLength = ((name.len() - 1) * size_of::<u16>()) as u32;
            ptr::copy_nonoverlapping(
                name.as_ptr(),
                ptr::addr_of_mut!((*info).FileName).cast(),
                name.len(),
            );
            win32(native::SetFileInformationByHandle(
                file.as_raw_handle(),
                native::FileRenameInfo,
                info.cast(),
                length as u32,
            ))
        }
    }

    // START_CONTRACT: sweep_stale_staging_windows
    //   PURPOSE: Remove staging files abandoned by a crashed save from the directory a save just wrote into.
    //   INPUTS: the directory path, its file identity and the staging file of this save, which
    //     supplies the owner identity of files this user creates.
    //   SIDE_EFFECTS: Deletes through an opened handle only regular, non-reparse, single-link files
    //     with the exact staging name, the same owner and an age of at least a day. Once per
    //     directory per process; bounded; never reports an error.
    // END_CONTRACT: sweep_stale_staging_windows
    pub(super) fn sweep_stale_staging_windows(parent_path: &Path, parent_id: (u64, [u8; 16]), reference: &File) {
        let mut index = [0; 8];
        index.copy_from_slice(&parent_id.1[..8]);
        if !stale_staging::first_visit((parent_id.0, u64::from_le_bytes(index))) {
            return;
        }
        let Ok(mut reference_descriptor) = security_descriptor(reference) else {
            return;
        };
        let Ok(reference_owner) = permissions(&mut reference_descriptor).map(|found| found.owner) else {
            return;
        };
        let Ok(listing) = fs::read_dir(parent_path) else {
            return;
        };
        let now = std::time::SystemTime::now();
        let mut examined = 0;
        let mut removed = 0;
        for item in listing {
            let Ok(item) = item else { break };
            if examined >= stale_staging::MAX_EXAMINED || removed >= stale_staging::MAX_REMOVED {
                break;
            }
            examined += 1;
            let name = item.file_name();
            if !name.to_str().is_some_and(|text| stale_staging::is_staging_name(text.as_bytes())) {
                continue;
            }
            let Ok(file) = OpenOptions::new()
                .access_mode(native::READ_CONTROL | native::DELETE | native::FILE_READ_ATTRIBUTES)
                .share_mode(SHARED | native::FILE_SHARE_DELETE)
                .custom_flags(native::FILE_FLAG_OPEN_REPARSE_POINT)
                .open(item.path())
            else {
                continue;
            };
            let Ok(metadata) = file.metadata() else { continue };
            let Ok(links) = link_count(&file) else { continue };
            // SAFETY: both identifiers borrow descriptors that are alive during the comparison.
            let owned_by_user = security_descriptor(&file)
                .and_then(|mut descriptor| {
                    permissions(&mut descriptor)
                        .map(|found| unsafe { Security::EqualSid(found.owner, reference_owner) } != 0)
                })
                .unwrap_or(false);
            let newest = [metadata.modified(), metadata.created()]
                .into_iter()
                .flatten()
                .max();
            let age = newest
                .and_then(|time| now.duration_since(time).ok())
                .map_or(0, |elapsed| elapsed.as_secs() as i64);
            let facts = stale_staging::Facts {
                regular: metadata.is_file()
                    && metadata.file_attributes() & native::FILE_ATTRIBUTE_REPARSE_POINT == 0,
                links: u64::from(links),
                owned_by_user,
                newest_age_secs: age,
            };
            if !stale_staging::eligible(facts) {
                continue;
            }
            let info = native::FILE_DISPOSITION_INFO { DeleteFile: true };
            // SAFETY: The typed buffer is initialized; deleting by handle targets only the verified file.
            let result = win32(unsafe {
                native::SetFileInformationByHandle(
                    file.as_raw_handle(),
                    native::FileDispositionInfo,
                    ptr::from_ref(&info).cast(),
                    size_of::<native::FILE_DISPOSITION_INFO>() as u32,
                )
            });
            match result {
                Ok(()) => removed += 1,
                Err(error) => {
                    safe_eprintln!("[FsCmd][write][BLOCK_STALE_STAGING_SKIPPED reason={error}]");
                }
            }
        }
        if removed > 0 {
            safe_eprintln!(
                "[FsCmd][write][BLOCK_STALE_STAGING_REMOVED removed={removed} examined={examined}]"
            );
        }
    }

    pub(super) fn write(
        path: &Path,
        bytes: &[u8],
        command: &str,
        exclusive: bool,
        created_parents: &[PathBuf],
        revalidate: impl Fn() -> Result<(), IpcError>,
        mut checkpoint: impl FnMut(super::WritePhase, Option<&mut File>) -> io::Result<()>,
    ) -> Result<(), IpcError> {
        let io_error = |error| IpcError::from_write_io(command, error);
        let name_occupied = || {
            let mut error = io_error(io::Error::from(io::ErrorKind::AlreadyExists));
            error.code = MT_FS_DESTINATION_EXISTS.into();
            error
        };
        let parent_path = path
            .parent()
            .ok_or_else(|| fs_caller_error(command, "Document has no parent directory"))?;
        let name = path
            .file_name()
            .ok_or_else(|| fs_caller_error(command, "Document has no file name"))?;
        if name.encode_wide().any(|unit| unit == b':' as u16) {
            return Err(fs_caller_error(
                command,
                "The target is a Windows file stream",
            ));
        }
        let parent = directory(parent_path).map_err(io_error)?;
        let parent_id = file_id(&parent).map_err(io_error)?;
        let ancestors = created_parents
            .iter()
            .filter(|item| item.as_path() != parent_path)
            .map(|item| directory(item))
            .collect::<io::Result<Vec<_>>>()
            .map_err(io_error)?;
        let check_parent = || {
            revalidate()?;
            let current = directory(parent_path)
                .and_then(|item| file_id(&item))
                .map_err(io_error)?;
            if current != parent_id {
                return Err(fs_caller_error(
                    command,
                    "The document directory changed during save",
                ));
            }
            Ok(())
        };
        check_parent()?;
        if exclusive && path.try_exists().map_err(io_error)? {
            return Err(name_occupied());
        }
        let previous = if exclusive {
            None
        } else {
            original(path).map_err(io_error)?
        };
        checkpoint(super::WritePhase::StageCreate, None).map_err(io_error)?;
        let mut staged = Staging::new(parent_path).map_err(io_error)?;
        checkpoint(super::WritePhase::StageWrite, Some(&mut staged.file)).map_err(io_error)?;
        staged.file.write_all(bytes).map_err(io_error)?;
        if let Some(target) = &previous {
            copy_streams(path, &staged.path).map_err(io_error)?;
            preserve_attributes(target, &staged.file).map_err(io_error)?;
            apply_security(target, &staged.file).map_err(io_error)?;
        }
        checkpoint(super::WritePhase::StageSync, Some(&mut staged.file)).map_err(io_error)?;
        staged.file.sync_all().map_err(io_error)?;
        check_parent()?;
        checkpoint(super::WritePhase::Publish, None).map_err(io_error)?;
        if let Some(target) = previous {
            let expected = file_id(&target).map_err(io_error)?;
            let current = original(path)
                .map_err(io_error)?
                .ok_or_else(|| fs_caller_error(command, "The document disappeared during save"))?;
            if file_id(&current).map_err(io_error)? != expected {
                return Err(fs_caller_error(command, "The document changed during save"));
            }
            drop(current);
            drop(target);
            rename_staged(&staged.file, path, true).map_err(io_error)?;
        } else {
            rename_staged(&staged.file, path, false).map_err(|error| {
                if exclusive && (error.kind() == io::ErrorKind::AlreadyExists || path.exists()) {
                    name_occupied()
                } else {
                    io_error(error)
                }
            })?;
        }
        staged.published = true;
        checkpoint(super::WritePhase::DirectorySync, None)
            .map_err(|source| IpcError::uncertain_write_durability(command, source))?;
        for affected in std::iter::once(&parent).chain(&ancestors) {
            affected
                .sync_all()
                .map_err(|source| IpcError::uncertain_write_durability(command, source))?;
        }
        // The save is acknowledged; abandoned staging files are removed on a best-effort basis.
        sweep_stale_staging_windows(parent_path, parent_id, &staged.file);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{self, Write};

    use super::{platform, WritePhase};

    #[cfg(unix)]
    fn staging_name(seed: u8) -> String {
        format!(".mark-write-{}.tmp", format!("{seed:02x}").repeat(16))
    }

    #[cfg(unix)]
    #[test]
    fn stale_staging_sweep_removes_only_eligible_files() {
        use std::os::unix::fs::symlink;
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let stale = root.join(staging_name(1));
        fs::write(&stale, b"abandoned").unwrap();
        let outside = root.join("outside.md");
        fs::write(&outside, b"keep").unwrap();
        let link = root.join(staging_name(2));
        symlink(&outside, &link).unwrap();
        let folder = root.join(staging_name(3));
        fs::create_dir(&folder).unwrap();
        let shared = root.join(staging_name(4));
        fs::write(&shared, b"two names").unwrap();
        fs::hard_link(&shared, root.join("alias.md")).unwrap();
        let other = root.join(".mark-write-nothex.tmp");
        fs::write(&other, b"other").unwrap();
        let document = root.join("note.md");
        fs::write(&document, b"document").unwrap();

        let parent = super::unix::directory_for_test(&root);
        let far_future = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            + 3 * 24 * 60 * 60;
        let (examined, removed) = super::unix::sweep_directory(&parent, far_future);

        assert_eq!(removed, 1);
        assert!(examined >= 7);
        assert!(!stale.exists());
        assert_eq!(fs::read(&outside).unwrap(), b"keep");
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(folder.is_dir());
        assert_eq!(fs::read(&shared).unwrap(), b"two names");
        assert!(other.exists() && document.exists());
    }

    #[cfg(unix)]
    #[test]
    fn stale_staging_sweep_keeps_files_younger_than_a_day() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let fresh = root.join(staging_name(5));
        fs::write(&fresh, b"in flight").unwrap();
        let parent = super::unix::directory_for_test(&root);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert_eq!(super::unix::sweep_directory(&parent, now).1, 0);
        assert_eq!(super::unix::sweep_directory(&parent, now + 23 * 60 * 60).1, 0);
        assert!(fresh.exists());
    }

    #[cfg(unix)]
    #[test]
    fn stale_staging_save_sweeps_its_folder_once_and_never_changes_the_result() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let target = root.join("document.md");
        super::super::stale_staging::forget_visits();
        let first = root.join(staging_name(6));
        let second = root.join(staging_name(7));
        fs::write(&first, b"abandoned").unwrap();
        super::skew_next_sweep_clock(3 * 24 * 60 * 60);
        super::write(&target, b"saved", "write", false, &[], || Ok(())).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"saved");
        assert!(!first.exists());

        fs::write(&second, b"abandoned later").unwrap();
        super::skew_next_sweep_clock(3 * 24 * 60 * 60);
        super::write(&target, b"saved again", "write", false, &[], || Ok(())).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"saved again");
        assert!(second.exists(), "a directory is swept once per process");
        super::skew_next_sweep_clock(0);
    }

    #[cfg(unix)]
    #[test]
    fn write_failure_reports_a_folder_at_the_target() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let target = root.join("document.md");
        fs::create_dir(&target).unwrap();
        let error = super::write(&target, b"x", "write", false, &[], || Ok(())).unwrap_err();
        assert_eq!(error.code, crate::m013b::error::MT_FS_IS_DIRECTORY);
        assert!(target.is_dir());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn write_failure_classifies_a_full_stage_and_keeps_the_original() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let target = root.join("document.md");
        fs::write(&target, b"original").unwrap();
        let error = platform::write(
            &target,
            b"replacement",
            "write",
            false,
            &[],
            || Ok(()),
            |phase, _| {
                if phase == WritePhase::StageSync {
                    return Err(io::Error::from_raw_os_error(rustix::io::Errno::NOSPC.raw_os_error()));
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(error.code, crate::m013b::error::MT_FS_DISK_FULL);
        assert_eq!(fs::read(&target).unwrap(), b"original");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn atomic_document_write_reports_a_regular_file_in_the_parent_chain() {
        let sandbox = tempfile::tempdir().unwrap();
        let parent_entry = sandbox.path().join("parent.md");
        fs::write(&parent_entry, b"existing document").unwrap();

        let target = parent_entry.join("nested").join("document.md");
        let error = super::missing_parents(&target).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::NotADirectory);
        assert_eq!(fs::read(&parent_entry).unwrap(), b"existing document");
        assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
    }

    #[test]
    fn atomic_document_write_preserves_a_winner_published_during_staging() {
        for (chosen, competing) in [
            ("document.md", "document.md"),
            ("Case.md", "case.md"),
            ("Café.md", "Café.md"),
        ] {
            let sandbox = tempfile::tempdir().unwrap();
            let root = sandbox.path().canonicalize().unwrap();
            let document = root.join(chosen);
            let winner = root.join(competing);
            let checks = std::cell::Cell::new(0);
            let result = super::write(&document, b"second attempt", "write", true, &[], || {
                checks.set(checks.get() + 1);
                if checks.get() == 2 {
                    fs::write(&winner, b"winning bytes").unwrap();
                }
                Ok(())
            });
            assert_eq!(fs::read(&winner).unwrap(), b"winning bytes");
            let count = fs::read_dir(&root).unwrap().count();
            match result {
                Err(error) => {
                    assert_eq!(error.code, crate::m013b::fs::MT_FS_DESTINATION_EXISTS);
                    assert_eq!(count, 1);
                    assert_eq!(fs::read(&document).unwrap(), b"winning bytes");
                }
                Ok(()) => {
                    assert_ne!(chosen, competing);
                    assert_eq!(count, 2);
                    assert_eq!(fs::read(&document).unwrap(), b"second attempt");
                }
            }
        }
    }

    #[test]
    fn atomic_document_write_distinguishes_failures_on_each_side_of_publication() {
        let original = b"exact original document";
        let replacement = b"complete new document";
        let command = "fs_write";
        for existed in [false, true] {
            for failure in [
                WritePhase::StageCreate,
                WritePhase::StageWrite,
                WritePhase::StageSync,
                WritePhase::Publish,
                WritePhase::DirectorySync,
            ] {
                let sandbox = tempfile::tempdir().unwrap();
                let root = sandbox.path().canonicalize().unwrap();
                let target = root.join("document.md");
                if existed {
                    fs::write(&target, original).unwrap();
                }
                let mut injected = false;
                let error = platform::write(
                    &target,
                    replacement,
                    command,
                    !existed,
                    &[],
                    || Ok(()),
                    |phase, stage| {
                        if phase != failure {
                            return Ok(());
                        }
                        injected = true;
                        if phase == WritePhase::StageWrite {
                            stage.unwrap().write_all(&replacement[..3]).unwrap();
                        }
                        Err(io::Error::from(io::ErrorKind::StorageFull))
                    },
                )
                .unwrap_err();
                assert!(injected, "{existed} {failure:?}: {error:?}");
                let committed = failure == WritePhase::DirectorySync;
                let expected_code = if committed {
                    "MT_FS_WRITE_DURABILITY_UNCERTAIN"
                } else {
                    "MT_FS_DISK_FULL"
                };
                assert_eq!(error.code, expected_code, "{existed} {failure:?}");
                let remaining = fs::read_dir(&root)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .collect::<Vec<_>>();
                if committed || existed {
                    assert_eq!(remaining, [target.clone()], "{existed} {failure:?}");
                    let expected = if committed {
                        replacement.as_slice()
                    } else {
                        original.as_slice()
                    };
                    assert_eq!(
                        fs::read(&target).unwrap(),
                        expected,
                        "{existed} {failure:?}"
                    );
                } else {
                    assert!(remaining.is_empty(), "{existed} {failure:?}: {remaining:?}");
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn atomic_document_write_identifies_files_without_128_bit_ids() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let document = root.join("document.md");
        super::REFUSE_FILE_ID_INFO.set(true);
        let created = super::write(&document, b"brand new", "write", true, &[], || Ok(()));
        let replaced = super::write(&document, b"second", "write", false, &[], || Ok(()));
        super::REFUSE_FILE_ID_INFO.set(false);
        created.unwrap();
        replaced.unwrap();
        assert_eq!(fs::read(&document).unwrap(), b"second");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    // Manual native check on a FAT or exFAT volume:
    // `set MARK_TEST_FAT_DIR=X:\\mq && cargo test -- --ignored fat_volume`.
    #[test]
    #[ignore]
    fn atomic_document_write_creates_and_replaces_files_on_a_fat_volume() {
        let root = std::path::PathBuf::from(std::env::var_os("MARK_TEST_FAT_DIR").unwrap());
        fs::create_dir_all(&root).unwrap();
        let document = root.join("atomic-fat-check.md");
        let _ = fs::remove_file(&document);
        super::write(&document, b"brand new", "write", true, &[], || Ok(())).unwrap();
        super::write(&document, b"second", "write", false, &[], || Ok(())).unwrap();
        assert_eq!(fs::read(&document).unwrap(), b"second");
        let staging = fs::read_dir(&root)
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().starts_with(".mark-write-"))
            .count();
        fs::remove_file(&document).unwrap();
        assert_eq!(staging, 0);
    }
}
