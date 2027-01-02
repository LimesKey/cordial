//! Free disk space, shared by everything that warns about it or refuses on it.

use std::path::Path;

/// Free bytes on the filesystem holding `path`, or `None` if it cannot be asked.
/// `None` is "unknown" and must never be reported as full.
pub fn free_bytes(path: &Path) -> Option<u64> {
    // The path may not be made yet, and statvfs on a missing path fails.
    let mut probe = path;
    while !probe.exists() {
        probe = probe.parent()?;
    }
    let stat = rustix::fs::statvfs(probe).ok()?;
    Some(stat.f_bavail.saturating_mul(stat.f_frsize))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_not_made_yet_is_still_answered() {
        assert!(super::free_bytes(&std::env::temp_dir().join("not-made-yet")).is_some());
    }
}
