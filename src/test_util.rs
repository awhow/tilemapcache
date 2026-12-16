//! Helpers shared by the test modules.

use std::path::{Path, PathBuf};

/// A database file in the temp directory, deleted when dropped.
pub struct TempDb(PathBuf);

impl TempDb {
    /// `name` must be unique across all tests, which run in parallel.
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "tilemapcache-test-{}-{name}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
