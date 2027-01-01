//! A folder for one test.

use std::{
    env, fs,
    ops::Deref,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

/// Tests run at the same time, and two may have the same name.
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// Goes away with the test, also when that fails.
pub struct Temp(PathBuf);

impl Temp {
    pub fn new(test: &str) -> Self {
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("wallgoat {test} {} {count}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Deref for Temp {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
