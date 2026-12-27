//! Installing a checked update on Linux, where only root may. The package brings `install-update`, which the
//! person at the screen may start as root without a password (its polkit rule). So it trusts nothing it is
//! given: it copies the download into a folder only root can write, checks the signature, size and SHA-256 of
//! that copy itself, and takes only a Tenfoot newer than its own. Going back uses only packages it kept
//! this way. Whoever starts it can install nothing but Tenfoot, and only a version signed with the release key.
//!
//! Here is everything but root and apt, so the rules are tested on any system.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use super::{
    HashingWriter, MANIFEST_NAME, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, Package, SIGNATURE_NAME, UpdateError,
    Version, verify_manifest,
};
use sha2::{Digest, Sha256};

/// Where the installed package and the one before it are kept. Only root writes here.
pub const KEPT: &str = "/var/lib/tenfoot/versions";

/// How a checked package goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Newer,
    Back,
    /// Over an install that was cut off halfway.
    Again,
}

/// What `install-update` does with a checked package.
pub type Install<'a> = &'a mut dyn FnMut(&Path, How) -> Result<(), String>;

pub struct Apply<'a> {
    /// A `minisign.pub` file's text.
    pub key: &'a str,
    pub package: Package,
    /// The version installed now.
    pub current: Version,
    /// The system says that the installed package is whole. False after a power cut while its files were replaced:
    /// this program may be the new version already, and the rest still the old one.
    pub whole: bool,
    pub kept: &'a Path,
}

impl Apply<'_> {
    /// Installs the update in `folder`: the manifest, its signature and the package.
    pub fn update(&self, folder: &Path, install: Install) -> Result<Version, String> {
        let manifest_bytes = read_small(&folder.join(MANIFEST_NAME), MAX_MANIFEST_BYTES)?;
        let signature = read_small(&folder.join(SIGNATURE_NAME), MAX_SIGNATURE_BYTES)?;
        let signature = String::from_utf8(signature).map_err(|_| UpdateError::BadSignature.message())?;
        let manifest =
            verify_manifest(&manifest_bytes, &signature, self.key, &self.package).map_err(|e| e.message())?;
        // An install that was cut off and has been finished since: there is nothing left to do.
        if manifest.version == self.current && self.whole {
            return Ok(self.current);
        }
        if manifest.version < self.current {
            return Err(format!("Version {} is older than {}.", manifest.version, self.current));
        }
        let disk = |e: std::io::Error| UpdateError::Disk(e.to_string()).message();
        std::fs::create_dir_all(self.kept).map_err(disk)?;
        for entry in std::fs::read_dir(self.kept).map_err(disk)?.flatten() {
            if entry.path().extension().is_some_and(|e| e == "part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        // A name of its own, so a second one started meanwhile cannot swap the checked copy.
        let part = self.kept.join(format!("{}.part", std::process::id()));
        let dest = self.kept.join(&manifest.file);
        let copied = (|| {
            let mut out = OpenOptions::new().write(true).create_new(true).open(&part).map_err(disk)?;
            let mut hashing = HashingWriter { inner: &mut out, hasher: Sha256::new() };
            // One byte more than the manifest says is already too much.
            let mut source = open_file(&folder.join(&manifest.file))?.take(manifest.size + 1);
            let size = std::io::copy(&mut source, &mut hashing).map_err(disk)?;
            let hash: String = hashing.hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
            out.flush().and_then(|()| out.sync_all()).map_err(disk)?;
            if size != manifest.size || hash != manifest.sha256 {
                return Err(UpdateError::BadHash.message());
            }
            std::fs::rename(&part, &dest).map_err(disk)
        })();
        if let Err(message) = copied {
            let _ = std::fs::remove_file(&part);
            return Err(message);
        }
        let finishing = manifest.version == self.current;
        if let Err(message) = install(&dest, if finishing { How::Again } else { How::Newer }) {
            let _ = std::fs::remove_file(&dest);
            return Err(message);
        }
        // The package just installed and the one before it.
        let before = if finishing { self.version_before() } else { Some(self.current) };
        self.keep_only(&[manifest.version, before.unwrap_or(manifest.version)]);
        Ok(manifest.version)
    }

    /// Finishes an install that a power cut stopped, with the package kept for it: this version's own, or the newer
    /// one that was going in. Each was checked before it was kept.
    pub fn repair(&self, install: Install) -> Result<Version, String> {
        if self.whole {
            return Ok(self.current);
        }
        let entries = std::fs::read_dir(self.kept).into_iter().flatten().flatten();
        let (version, path) = entries
            .filter_map(|e| self.package.version_in(&e.file_name().to_string_lossy()).map(|v| (v, e.path())))
            .filter(|(v, _)| *v >= self.current)
            .min_by_key(|(v, _)| *v)
            .ok_or("The package of this version is not kept on this PC.")?;
        install(&path, How::Again)?;
        Ok(version)
    }

    fn version_before(&self) -> Option<Version> {
        self.package.newest_before(self.kept, self.current).map(|(version, _)| version)
    }

    /// Installs the kept version before this one again. The one left behind is not kept: going back must never
    /// lead to it later.
    pub fn go_back(&self, install: Install) -> Result<Version, String> {
        let (version, path) =
            self.package.newest_before(self.kept, self.current).ok_or("No earlier version is kept on this PC.")?;
        install(&path, How::Back)?;
        self.keep_only(&[version]);
        Ok(version)
    }

    fn keep_only(&self, versions: &[Version]) {
        for entry in std::fs::read_dir(self.kept).into_iter().flatten().flatten() {
            let version = self.package.version_in(&entry.file_name().to_string_lossy());
            if version.is_some_and(|v| !versions.contains(&v)) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Opens an ordinary file: no link is followed, and a pipe or a device can neither block nor be read.
fn open_file(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NOFOLLOW.union(rustix::fs::OFlags::NONBLOCK).bits() as i32);
    }
    let name = || path.file_name().map(PathBuf::from).unwrap_or_default().display().to_string();
    let file = options.open(path).map_err(|e| format!("{} could not be opened ({e}).", name()))?;
    if file.metadata().is_ok_and(|m| m.is_file()) { Ok(file) } else { Err(format!("{} is not a file.", name())) }
}

fn read_small(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open_file(path)?.take(limit + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit { Err(UpdateError::TooLarge.message()) } else { Ok(bytes) }
}
