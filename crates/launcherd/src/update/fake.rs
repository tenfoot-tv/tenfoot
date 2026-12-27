//! Fakes for the updater's tests: a release "server" that serves files from
//! memory (no network), and an installer runner that only records.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{Fetch, FetchError, RunInstaller};

/// A fake GitHub: URL to bytes. `offline` fails every GET; `cut_after` breaks
/// off any body after that many bytes (an interrupted download).
#[derive(Default)]
pub struct FakeRelease {
    pub files: Mutex<BTreeMap<String, Vec<u8>>>,
    pub offline: Mutex<bool>,
    pub cut_after: Mutex<Option<u64>>,
    /// Every URL asked for, in order.
    pub asked: Mutex<Vec<String>>,
}

impl FakeRelease {
    pub fn put(&self, url: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        self.files.lock().unwrap().insert(url.into(), bytes.into());
    }

    pub fn set_offline(&self, offline: bool) {
        *self.offline.lock().unwrap() = offline;
    }

    pub fn set_cut_after(&self, bytes: Option<u64>) {
        *self.cut_after.lock().unwrap() = bytes;
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Fetch for FakeRelease {
    fn get(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, FetchError> {
        self.asked.lock().unwrap().push(url.to_owned());
        if *self.offline.lock().unwrap() {
            return Err(FetchError::Offline("the fake network is off".into()));
        }
        let body = self.files.lock().unwrap().get(url).cloned().ok_or(FetchError::NotFound)?;
        let cut = *self.cut_after.lock().unwrap();
        let mut got = 0u64;
        for chunk in body.chunks(1024) {
            if cut.is_some_and(|c| got >= c) {
                return Err(FetchError::Broken("the fake connection broke off".into()));
            }
            got += chunk.len() as u64;
            if got > limit {
                return Err(FetchError::TooLarge);
            }
            sink.write_all(chunk).map_err(|e| FetchError::Write(e.to_string()))?;
            progress(got);
        }
        Ok(got)
    }
}

/// Records each installer run (program, install folder); `fail` makes it refuse.
#[derive(Default)]
pub struct FakeInstaller {
    pub runs: Mutex<Vec<(PathBuf, PathBuf)>>,
    pub fail: Mutex<Option<String>>,
    pub waits: std::sync::atomic::AtomicBool,
}

impl FakeInstaller {
    pub fn runs(&self) -> Vec<(PathBuf, PathBuf)> {
        self.runs.lock().unwrap().clone()
    }
}

impl RunInstaller for FakeInstaller {
    fn run(&self, installer: &Path, install_dir: &Path) -> Result<(), String> {
        if let Some(why) = self.fail.lock().unwrap().clone() {
            return Err(why);
        }
        self.runs.lock().unwrap().push((installer.to_path_buf(), install_dir.to_path_buf()));
        Ok(())
    }

    fn waits(&self) -> bool {
        self.waits.load(std::sync::atomic::Ordering::Relaxed)
    }
}
