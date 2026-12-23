//! What the test files that need mods on disk share.

use std::fs;
use std::path::PathBuf;

use xxmi_core::paths::resolve_path;

/// A temporary folder for a test's files, removed when the test ends.
pub struct Dir(pub PathBuf);

impl Dir {
    /// `name` must be unique within the test file: its tests run in parallel.
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xxmi-{name}-{}", std::process::id()));

        // Usually there is nothing to remove: only a killed run leaves its folder behind.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        Self(resolve_path(&dir))
    }

    pub fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        // A test may have removed the folder itself, and a panic here would hide its failure.
        let _ = fs::remove_dir_all(&self.0);
    }
}
