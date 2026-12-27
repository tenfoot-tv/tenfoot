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

/// What `install-update` does with a checked package: `(package, going back)`.
pub type Install<'a> = &'a mut dyn FnMut(&Path, bool) -> Result<(), String>;

pub struct Apply<'a> {
    /// A `minisign.pub` file's text.
    pub key: &'a str,
    pub package: Package,
    /// The version installed now.
    pub current: Version,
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
        if manifest.version == self.current {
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
        if let Err(message) = install(&dest, false) {
            let _ = std::fs::remove_file(&dest);
            return Err(message);
        }
        // The package just installed and the one before it.
        self.keep_only(&[manifest.version, self.current]);
        Ok(manifest.version)
    }

    /// Installs the kept version before this one again. The one left behind is not kept: going back must never
    /// lead to it later.
    pub fn go_back(&self, install: Install) -> Result<Version, String> {
        let (version, path) =
            self.package.newest_before(self.kept, self.current).ok_or("No earlier version is kept on this PC.")?;
        install(&path, true)?;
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
