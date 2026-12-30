//! Portable settings only. Restore validates a separate tree before replacing anything.
use crate::config::{Config, ConfigPaths};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const PARTS: &[&str] = &["config.json", "rows.json", "input.json", "apps", "skins", "themes", "icons", "wallpapers"];
const LIMIT: u64 = 256 * 1024 * 1024;
const NAME: &str = "Tenfoot.zip";

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid Tenfoot backup")
}

fn allowed(name: &str) -> bool {
    if name.len() > 1024 || name.matches('/').count() > 16 {
        return false;
    }
    let mut pieces = name.split('/');
    let first = pieces.next().unwrap_or_default();
    PARTS.contains(&first)
        && (first.ends_with(".json") == !name.contains('/'))
        && name.split('/').all(|p| {
            let stem = p.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
            let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                || (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit();
            !reserved
                && !p.is_empty()
                && !p.ends_with(['.', ' '])
                && !p.contains([':', '\\'])
                && !p.chars().any(char::is_control)
        })
}

fn add(zip: &mut ZipWriter<File>, root: &Path, name: &str, left: &mut u64, count: &mut usize) -> io::Result<()> {
    let path = root.join(name);
    let meta = fs::symlink_metadata(&path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(invalid());
        }
    }
    if (!allowed(name) && !PARTS.contains(&name)) || meta.file_type().is_symlink() {
        return Err(invalid());
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            let part = entry?.file_name().into_string().map_err(|_| invalid())?;
            add(zip, root, &format!("{name}/{part}"), left, count)?;
        }
    } else if meta.is_file() {
        *count += 1;
        if *count > 10000 || meta.len() > *left {
            return Err(invalid());
        }
        zip.start_file(name, SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated))
            .map_err(io::Error::other)?;
        let n = io::copy(&mut File::open(path)?.take(*left + 1), zip)?;
        *left = left.checked_sub(n).ok_or_else(invalid)?;
    } else {
        return Err(invalid());
    }
    Ok(())
}

pub fn save(paths: &ConfigPaths, folder: &Path) -> io::Result<usize> {
    let target = folder.join(NAME);
    if folder.canonicalize()?.starts_with(paths.root.canonicalize()?) {
        return Err(invalid());
    }
    let temp = folder.join("Tenfoot.zip.part");
    let mut zip = ZipWriter::new(File::create_new(&temp)?);
    let result = (|| {
        let mut config = serde_json::to_value(paths.load_config()?)?;
        config.as_object_mut().ok_or_else(invalid)?.remove("adminCodeHash");
        zip.start_file("config.json", SimpleFileOptions::default()).map_err(io::Error::other)?;
        let bytes = serde_json::to_vec(&config)?;
        zip.write_all(&bytes)?;
        let mut left = LIMIT.checked_sub(bytes.len() as u64).ok_or_else(invalid)?;
        let mut count = 1;
        for &part in &PARTS[1..] {
            if paths.root.join(part).try_exists()? {
                add(&mut zip, &paths.root, part, &mut left, &mut count)?;
            }
        }
        zip.finish().map_err(io::Error::other)?.sync_all()?;
        fs::rename(&temp, target)?;
        Ok(count)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

// Normal config loading supplies missing fields for first use. A backup must
// name its version explicitly, even if the rest of a future format is unknown.
fn staged_config(stage: &ConfigPaths) -> io::Result<Config> {
    #[derive(serde::Deserialize)]
    struct Version {
        schema: u32,
    }
    let bytes = fs::read(stage.config_file())?;
    let version: Version = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if version.schema > crate::config::CONFIG_SCHEMA_VERSION {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "Newer Tenfoot backup"));
    }
    if version.schema != crate::config::CONFIG_SCHEMA_VERSION {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

fn unpack(file: File, stage: &ConfigPaths) -> io::Result<usize> {
    let mut zip = ZipArchive::new(file).map_err(io::Error::other)?;
    if zip.len() > 10000 {
        return Err(invalid());
    }
    let mut names = BTreeSet::new();
    let mut left = LIMIT;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(io::Error::other)?;
        let name = entry.name().map_err(|_| invalid())?.into_owned();
        if !allowed(&name)
            || entry.is_dir()
            || entry.is_symlink()
            || entry.encrypted()
            || !names.insert(name.to_lowercase())
        {
            return Err(invalid());
        }
        let path = stage.root.join(name);
        fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
        let bytes = io::copy(&mut entry.take(left + 1), &mut File::create_new(path)?)?;
        left = left.checked_sub(bytes).ok_or_else(invalid)?;
    }
    staged_config(stage)?;
    if !stage.load_apps()?.1.is_empty() {
        return Err(invalid());
    }
    if let Some(rows) = crate::config::read_json::<crate::apps::RowsFile>(&stage.rows_file())? {
        rows.validate().map_err(|_| invalid())?;
    }
    Ok(names.len())
}

pub fn prepare(paths: &ConfigPaths, folder: &Path) -> io::Result<usize> {
    let archive = File::open(folder.join(NAME))?;
    if archive.metadata()?.len() > LIMIT + 8 * 1024 * 1024 {
        return Err(invalid());
    }
    let work = paths.root.join("restore-in-progress");
    fs::create_dir(&work)?;
    let stage = ConfigPaths::new(work.join("new"));
    let result = unpack(archive, &stage);
    if result.is_err() {
        let _ = fs::remove_dir_all(work);
    }
    result
}

pub fn install(paths: &ConfigPaths, count: usize) -> io::Result<usize> {
    let work = paths.root.join("restore-in-progress");
    let stage = ConfigPaths::new(work.join("new"));
    let old = work.join("old");
    let mut replaced = vec![];
    let mut saved = vec![];
    let result = (|| {
        fs::create_dir(&old)?;
        let current = paths.load_config()?;
        // A missing staged file is an interrupted restore, never a default setup.
        let mut config = staged_config(&stage)?;
        config.shell_mode = current.shell_mode;
        config.autolaunch = current.autolaunch;
        config.admin_code_hash = current.admin_code_hash;
        config.code_asks = current.code_asks;
        config.screen_inset = current.screen_inset;
        stage.save_config(&config)?;
        // A backup from before a look changed brings back the look it had.
        crate::theme::keep_earlier_looks(&stage).map_err(io::Error::other)?;
        for &part in PARTS {
            let live = paths.root.join(part);
            if live.try_exists()? {
                fs::rename(&live, old.join(part))?;
                saved.push(part);
            }
            if stage.root.join(part).try_exists()? {
                fs::rename(stage.root.join(part), &live)?;
                replaced.push(part);
            }
        }
        Ok(count)
    })();
    if result.is_err() {
        // Leave the recovery directory intact if any rollback step fails.
        for part in replaced {
            fs::rename(paths.root.join(part), stage.root.join(part))?;
        }
        for part in saved {
            fs::rename(old.join(part), paths.root.join(part))?;
        }
    }
    // Cleanup trouble cannot undo a successful installation.
    let _ = fs::remove_dir_all(work);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_drive_bad_zip_and_newer_setup_leave_live_files_alone() {
        let root = std::env::temp_dir().join(format!("tenfoot-restore-{}", std::process::id()));
        let paths = ConfigPaths::new(root.join("live"));
        let drive = root.join("usb");
        let config = Config { lite: true, ..Default::default() };
        paths.save_config(&config).unwrap();
        let check = || {
            assert_eq!(paths.load_config().unwrap(), config);
            assert!(!paths.root.join("restore-in-progress").exists());
        };
        assert_eq!(prepare(&paths, &drive).unwrap_err().kind(), io::ErrorKind::NotFound);
        check();
        fs::create_dir(&drive).unwrap();
        fs::write(drive.join(NAME), b"PK incomplete").unwrap();
        assert!(prepare(&paths, &drive).is_err());
        check();
        // An empty JSON object would otherwise deserialize as a factory reset.
        let mut empty = ZipWriter::new(File::create(drive.join(NAME)).unwrap());
        empty.start_file("config.json", SimpleFileOptions::default()).unwrap();
        empty.write_all(b"{}").unwrap();
        empty.finish().unwrap();
        assert_eq!(prepare(&paths, &drive).unwrap_err().kind(), io::ErrorKind::InvalidData);
        check();
        let mut zip = ZipWriter::new(File::create(drive.join(NAME)).unwrap());
        zip.start_file("config.json", SimpleFileOptions::default()).unwrap();
        let future = Config { schema: crate::config::CONFIG_SCHEMA_VERSION + 1, ..Default::default() };
        serde_json::to_writer(&mut zip, &future).unwrap();
        zip.finish().unwrap();
        assert_eq!(prepare(&paths, &drive).unwrap_err().kind(), io::ErrorKind::Unsupported);
        check();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_setup_paths_are_portable() {
        for path in [
            "../config.json",
            "apps/../x",
            "icons/C:/x",
            "themes/a\\b",
            "profiles/cookie",
            "adminCodeHash",
            "apps/foo.",
        ] {
            assert!(!allowed(path), "{path}");
        }
        for path in ["config.json", "rows.json", "apps/player.json", "icons/custom/x.png"] {
            assert!(allowed(path));
        }
    }
}
