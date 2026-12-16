// FILE: src-tauri/src/m013b/fs/stale_staging.rs
// START_MODULE_CONTRACT
//   PURPOSE: Decide which abandoned document staging files may be deleted after a successful save.
//   SCOPE: Exact staging name test, eligibility facts, limits and the once-per-directory gate. The
//          platform sweeps live in atomic_write.rs because they use its pinned-directory helpers.
//   DEPENDS: std only.
//   LINKS: M-002, V-M-002, C-FS-SAVE-FAILURE-GUIDANCE.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   MIN_AGE_SECS - a staging file must be at least this old.
//   MAX_EXAMINED - entries examined by one sweep.
//   MAX_REMOVED - files removed by one sweep.
//   is_staging_name - exact .mark-write-<32 lowercase hex>.tmp name test.
//   Facts - what a no-follow lookup learned about one candidate.
//   eligible - the deletion rule.
//   first_visit - true once per directory identity per process.
//   forget_visits - test-only reset of the visited set.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-FS-SAVE-FAILURE-GUIDANCE T-002: stale staging policy.
// END_CHANGE_SUMMARY

use std::sync::Mutex;

/// A staging file must be at least a day old, so a save that is still running is never affected.
pub(super) const MIN_AGE_SECS: i64 = 24 * 60 * 60;
pub(super) const MAX_EXAMINED: usize = 20_000;
pub(super) const MAX_REMOVED: usize = 64;
const VISITED_LIMIT: usize = 256;

static VISITED: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

pub(super) fn is_staging_name(name: &[u8]) -> bool {
    const PREFIX: &[u8] = b".mark-write-";
    const SUFFIX: &[u8] = b".tmp";
    name.len() == PREFIX.len() + 32 + SUFFIX.len()
        && name.starts_with(PREFIX)
        && name.ends_with(SUFFIX)
        && name[PREFIX.len()..PREFIX.len() + 32]
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Facts {
    pub regular: bool,
    pub links: u64,
    pub owned_by_user: bool,
    /// Age of the most recent of the modification and status-change times, in seconds.
    pub newest_age_secs: i64,
}

pub(super) fn eligible(facts: Facts) -> bool {
    facts.regular
        && facts.links == 1
        && facts.owned_by_user
        && facts.newest_age_secs >= MIN_AGE_SECS
}

/// True the first time a directory identity is seen by this process.
pub(super) fn first_visit(identity: (u64, u64)) -> bool {
    let mut visited = VISITED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if visited.contains(&identity) {
        return false;
    }
    if visited.len() >= VISITED_LIMIT {
        visited.clear();
    }
    visited.push(identity);
    true
}

/// Test-only: forget visited directories, whose inode numbers a later temporary directory may reuse.
#[cfg(test)]
pub(super) fn forget_visits() {
    VISITED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_staging_name_is_exact() {
        let hex = "0123456789abcdef0123456789abcdef";
        assert!(is_staging_name(format!(".mark-write-{hex}.tmp").as_bytes()));
        for bad in [
            format!(".mark-write-{}.tmp", hex.to_uppercase()),
            format!(".mark-write-{}.tmp", &hex[1..]),
            format!(".mark-write-{hex}0.tmp"),
            format!("mark-write-{hex}.tmp"),
            format!(".mark-write-{hex}.tmp.bak"),
            format!(".mark-write-{hex}.TMP"),
            format!(".mark-write-{}g.tmp", &hex[1..]),
            ".mark-write-.tmp".to_string(),
            "notes.md".to_string(),
        ] {
            assert!(!is_staging_name(bad.as_bytes()), "{bad}");
        }
    }

    #[test]
    fn stale_staging_eligibility_requires_every_condition() {
        let base = Facts { regular: true, links: 1, owned_by_user: true, newest_age_secs: MIN_AGE_SECS };
        assert!(eligible(base));
        assert!(!eligible(Facts { regular: false, ..base }));
        assert!(!eligible(Facts { links: 2, ..base }));
        assert!(!eligible(Facts { owned_by_user: false, ..base }));
        assert!(!eligible(Facts { newest_age_secs: MIN_AGE_SECS - 1, ..base }));
    }

    #[test]
    fn stale_staging_gate_admits_a_directory_once() {
        let identity = (u64::MAX - 7, u64::MAX - 9);
        assert!(first_visit(identity));
        assert!(!first_visit(identity));
        assert!(first_visit((identity.0, identity.1 - 1)));
    }
}
