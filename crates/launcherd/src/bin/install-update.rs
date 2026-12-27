//! `install-update <folder>` or `install-update --back`: started as root by Tenfoot through its polkit rule. What it
//! accepts and why is in `launcherd::update::apply`; this file is only the root check and apt.

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(match linux::run() {
        Ok(version) => {
            println!("Tenfoot {version} is installed.");
            0
        }
        Err(message) => {
            eprintln!("{message}");
            1
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("install-update is only for Linux.");
    std::process::exit(1);
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::Path;
    use std::process::{Command, Stdio};

    use launcherd::update::{Package, Version, apply, release_key};
    use rustix::fs::Mode;

    pub fn run() -> Result<Version, String> {
        if !rustix::process::geteuid().is_root() {
            return Err("install-update is started by Tenfoot itself.".into());
        }
        // What it writes must be root's alone, whatever the person who started it had set.
        rustix::process::umask(Mode::WGRP | Mode::WOTH);
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let apply = apply::Apply {
            key: release_key().ok_or("This copy of Tenfoot was built without the release key.")?,
            package: Package::of_this_system(),
            current: Version::this_build(),
            kept: Path::new(apply::KEPT),
        };
        match args.as_slice() {
            [word] if word == "--back" => apply.go_back(&mut apt),
            [folder] => apply.update(Path::new(folder), &mut apt),
            _ => Err("Usage: install-update <folder> | --back".into()),
        }
    }

    /// apt rather than dpkg: it also brings a package a new version needs, and refuses before it changes anything.
    fn apt(package: &Path, back: bool) -> Result<(), String> {
        let mut command = Command::new("/usr/bin/apt-get");
        command
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .env("DEBIAN_FRONTEND", "noninteractive")
            .current_dir("/")
            .args(["install", "--yes", "--no-install-recommends", "--no-remove"])
            .args(["-o", "DPkg::Lock::Timeout=120", "-o", "Dpkg::Options::=--force-confold"]);
        if back {
            command.arg("--allow-downgrades");
        }
        let out = command
            .arg(package)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("apt-get could not start ({e})."))?;
        if out.status.success() {
            return Ok(());
        }
        eprintln!("{}", String::from_utf8_lossy(&out.stderr).trim());
        Err("Linux could not install the update. Is another program installing something, or is the disk full?".into())
    }
}
