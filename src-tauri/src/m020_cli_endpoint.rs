// FILE: src-tauri/src/m020_cli_endpoint.rs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: M-020 discovery of the per-profile `mark cli` control channel: the
//            descriptor file under the profile data root, stale-PID detection,
//            the channel address (Unix socket path or Windows pipe name) and the
//            client-side connect.
//   SCOPE:   File I/O and one connect call. No framing, no Tauri, no listener
//            (the listener lives in m001_cli_channel). The file and the socket
//            are readable and writable by the owning OS user only.
//   DEPENDS: serde_json, sha2, rustix (unix), std::fs.
//   LINKS:   .grace/changes/archive/C-AGENT-CLI/spec.xml R-5, R-8, R-10;
//            .grace/graph runtime M-020; .grace/verification runtime V-M-020.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   Descriptor - pid, startedAt, protocol range, app version, edition, address
//   descriptor_path / read_descriptor / write_descriptor / remove_descriptor
//   is_pid_alive - stale-PID detection
//   channel_address - Unix socket path or Windows pipe name for a data root
//   connect - open the channel named by a descriptor
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-020: initial endpoint discovery.
// END_CHANGE_SUMMARY

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub const DESCRIPTOR_FILE: &str = "cli-endpoint.json";
/// sockaddr_un.sun_path is 104 bytes on macOS, 108 on Linux; stay below both.
#[cfg(unix)]
const MAX_SOCKET_PATH_BYTES: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Descriptor {
    pub pid: u32,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "protocolMin")]
    pub protocol_min: u32,
    #[serde(rename = "protocolMax")]
    pub protocol_max: u32,
    #[serde(rename = "appVersion")]
    pub app_version: String,
    pub edition: String,
    pub address: String,
}

pub fn descriptor_path(data_root: &Path) -> PathBuf {
    data_root.join(DESCRIPTOR_FILE)
}

// START_BLOCK_DESCRIPTOR_IO
pub fn read_descriptor(data_root: &Path) -> Option<Descriptor> {
    let text = std::fs::read_to_string(descriptor_path(data_root)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Atomic write (temp file + rename) with owner-only permissions.
pub fn write_descriptor(data_root: &Path, descriptor: &Descriptor) -> io::Result<()> {
    std::fs::create_dir_all(data_root)?;
    let target = descriptor_path(data_root);
    let temp = data_root.join(format!("{DESCRIPTOR_FILE}.{}.tmp", std::process::id()));
    let body = serde_json::to_vec_pretty(descriptor).map_err(io::Error::other)?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temp)?;
        file.write_all(&body)?;
        file.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        // Windows: the profile data root lives under the user's roaming profile,
        // whose ACL already restricts it to the owner, SYSTEM and administrators.
        std::fs::write(&temp, &body)?;
    }
    std::fs::rename(&temp, &target)
}

/// Remove the descriptor only when it still names this process.
pub fn remove_descriptor(data_root: &Path, pid: u32) {
    if read_descriptor(data_root).is_some_and(|descriptor| descriptor.pid == pid) {
        let _ = std::fs::remove_file(descriptor_path(data_root));
    }
}
// END_BLOCK_DESCRIPTOR_IO

// START_BLOCK_STALE_PID
/// True when a process with this id exists. A false answer means the
/// descriptor is stale.
pub fn is_pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Some(pid) = i32::try_from(pid).ok().and_then(rustix::process::Pid::from_raw) else {
            return false;
        };
        match rustix::process::test_kill_process(pid) {
            Ok(()) => true,
            // EPERM: the process exists but belongs to someone else.
            Err(error) => error == rustix::io::Errno::PERM,
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        // SAFETY: OpenProcess/CloseHandle are plain Win32 calls; the handle is closed immediately.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            CloseHandle(handle);
            true
        }
    }
}
// END_BLOCK_STALE_PID

// START_BLOCK_ADDRESS
fn short_hash(seed: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(seed.as_bytes());
    digest.iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// Channel address for a profile.
///
/// Unix: `<data root>/cli.sock`, or a short per-user directory under `/tmp`
/// when that path would not fit in `sockaddr_un`. Windows: a per-profile named
/// pipe. A dev profile and a release profile never share an address because
/// the data root is derived from the boot identifier.
pub fn channel_address(data_root: &Path) -> String {
    #[cfg(unix)]
    {
        let preferred = data_root.join("cli.sock");
        if preferred.as_os_str().len() <= MAX_SOCKET_PATH_BYTES {
            return preferred.to_string_lossy().into_owned();
        }
        let uid = rustix::process::geteuid().as_raw();
        format!("/tmp/mark-cli-{uid}/{}.sock", short_hash(&data_root.to_string_lossy()))
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_default();
        format!(r"\\.\pipe\mark-cli-{}", short_hash(&format!("{user}|{}", data_root.display())))
    }
}
// END_BLOCK_ADDRESS

// START_BLOCK_CONNECT
/// One connected, blocking channel stream.
pub trait Stream: io::Read + io::Write + Send {}
impl<T: io::Read + io::Write + Send> Stream for T {}

/// Connect to the channel named by the descriptor. The caller already
/// established that the descriptor's process is alive.
pub fn connect(descriptor: &Descriptor) -> io::Result<Box<dyn Stream>> {
    #[cfg(unix)]
    {
        let stream = std::os::unix::net::UnixStream::connect(&descriptor.address)?;
        Ok(Box::new(stream))
    }
    #[cfg(windows)]
    {
        // ERROR_PIPE_BUSY (231): every instance is serving a client; retry briefly.
        let mut attempts = 0;
        loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&descriptor.address) {
                Ok(file) => return Ok(Box::new(file)),
                Err(error) if error.raw_os_error() == Some(231) && attempts < 50 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(error) => return Err(error),
            }
        }
    }
}
// END_BLOCK_CONNECT

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(pid: u32) -> Descriptor {
        Descriptor {
            pid,
            started_at: "2026-12-16T00:00:00Z".into(),
            protocol_min: 1,
            protocol_max: 1,
            app_version: "0.0.0".into(),
            edition: "desktop".into(),
            address: "/tmp/x.sock".into(),
        }
    }

    #[test]
    fn descriptor_round_trips_and_removal_requires_the_owning_pid() {
        let dir = std::env::temp_dir().join(format!("mark-cli-endpoint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_descriptor(&dir, &descriptor(4242)).unwrap();
        assert_eq!(read_descriptor(&dir), Some(descriptor(4242)));
        remove_descriptor(&dir, 1);
        assert!(read_descriptor(&dir).is_some(), "another pid must not remove the descriptor");
        remove_descriptor(&dir, 4242);
        assert!(read_descriptor(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn descriptor_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mark-cli-endpoint-perm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_descriptor(&dir, &descriptor(1)).unwrap();
        let mode = std::fs::metadata(descriptor_path(&dir)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn current_process_is_alive_and_an_impossible_pid_is_stale() {
        assert!(is_pid_alive(std::process::id()));
        assert!(!is_pid_alive(u32::MAX));
    }

    #[cfg(unix)]
    #[test]
    fn long_data_roots_fall_back_to_a_short_socket_path() {
        let short = channel_address(Path::new("/data/mark"));
        assert_eq!(short, "/data/mark/cli.sock");
        let long_root = format!("/{}", "a".repeat(120));
        let fallback = channel_address(Path::new(&long_root));
        assert!(fallback.starts_with("/tmp/mark-cli-") && fallback.len() < MAX_SOCKET_PATH_BYTES);
        assert_eq!(fallback, channel_address(Path::new(&long_root)), "address is deterministic per profile");
    }
}
