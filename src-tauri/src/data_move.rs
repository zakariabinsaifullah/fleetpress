//! The app's identifier changed from `me.rasel.fleetpress` to `com.devzakaria.fleetpress`,
//! and the data folder is named after it. On the first start under the new name, copy the
//! old folder's database across, so no site, key reference or history is lost.
//!
//! Secrets are not in this folder: they stay in the OS keychain under the service name
//! "FleetPress", which does not depend on the identifier.

use std::io;
use std::path::Path;

/// The identifier FleetPress used before 2026-12-01.
pub const OLD_IDENTIFIER: &str = "me.rasel.fleetpress";

/// Files that make up the database. The -wal and -shm files hold changes not yet folded
/// into the main file, so they must travel with it.
const FILES: [&str; 3] = ["fleetpress.db", "fleetpress.db-wal", "fleetpress.db-shm"];

/// Copies the old data folder's database into `data_dir` when `data_dir` has none yet.
/// Returns whether anything was copied. The old folder is left as it was.
pub fn adopt_old_data(data_dir: &Path) -> io::Result<bool> {
    let Some(parent) = data_dir.parent() else {
        return Ok(false);
    };
    let old_dir = parent.join(OLD_IDENTIFIER);
    if old_dir == data_dir || data_dir.join(FILES[0]).exists() || !old_dir.join(FILES[0]).is_file()
    {
        return Ok(false);
    }
    // Copy into a side folder, then move each file into place: a copy cut short leaves
    // no half database where the app would open it.
    let staging = parent.join(format!(".fleetpress-moving-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let copied = (|| {
        for name in FILES {
            let from = old_dir.join(name);
            if from.is_file() {
                std::fs::copy(&from, staging.join(name))?;
            }
        }
        std::fs::create_dir_all(data_dir)?;
        // The main file last: until it is in place, the next start simply tries again.
        for name in FILES.iter().rev() {
            let staged = staging.join(name);
            if staged.is_file() {
                std::fs::rename(&staged, data_dir.join(name))?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    copied.map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fp-move-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    #[test]
    fn copies_the_old_database_once_and_leaves_the_old_folder() {
        let root = scratch("copy");
        let old = root.join(OLD_IDENTIFIER);
        std::fs::create_dir_all(&old).expect("old");
        std::fs::write(old.join("fleetpress.db"), b"main").expect("db");
        std::fs::write(old.join("fleetpress.db-wal"), b"wal").expect("wal");
        let new = root.join("com.devzakaria.fleetpress");

        assert!(adopt_old_data(&new).expect("copy"));
        assert_eq!(
            std::fs::read(new.join("fleetpress.db")).expect("db"),
            b"main"
        );
        assert_eq!(
            std::fs::read(new.join("fleetpress.db-wal")).expect("wal"),
            b"wal"
        );
        assert!(
            old.join("fleetpress.db").is_file(),
            "the old folder is kept"
        );

        // Once the new folder has a database it is never overwritten.
        std::fs::write(new.join("fleetpress.db"), b"newer").expect("db");
        assert!(!adopt_old_data(&new).expect("second"));
        assert_eq!(
            std::fs::read(new.join("fleetpress.db")).expect("db"),
            b"newer"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn does_nothing_without_old_data() {
        let root = scratch("none");
        assert!(!adopt_old_data(&root.join("com.devzakaria.fleetpress")).expect("none"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
