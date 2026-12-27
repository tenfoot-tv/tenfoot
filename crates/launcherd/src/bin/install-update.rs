//! `install-update <folder>`, `install-update --back` or `install-update --repair`: started as root by Tenfoot through
//! its polkit rule. What it accepts and why is in `launcherd::update::apply`; this file is only the root check, apt
//! and dpkg.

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
    use std::fs::{File, OpenOptions};
    use std::path::Path;
    use std::process::{Command, Stdio};

    use launcherd::platform::linux::installer::package_is_whole;
    use launcherd::update::{Package, Version, apply, release_key};
    use rustix::fs::Mode;

    pub fn run() -> Result<Version, String> {
        if !rustix::process::geteuid().is_root() {
            return Err("install-update is started by Tenfoot itself.".into());
        }
        // What it writes must be root's alone, whatever the person who started it had set.
        rustix::process::umask(Mode::WGRP | Mode::WOTH);
        // One at a time: held until this program ends.
        let _lock = only_one()?;
        // A power cut in the middle of an install leaves apt refusing everything until this has run.
        let _ = root_command("/usr/bin/dpkg").args(["--configure", "-a", "--force-confold"]).output();
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let apply = apply::Apply {
            key: release_key().ok_or("This copy of Tenfoot was built without the release key.")?,
            package: Package::of_this_system(),
            current: Version::this_build(),
            whole: package_is_whole(root_command("/usr/bin/dpkg-query")),
            kept: Path::new(apply::KEPT),
        };
        match args.as_slice() {
            [word] if word == "--back" => apply.go_back(&mut install),
            [word] if word == "--repair" => apply.repair(&mut install),
            [folder] => apply.update(Path::new(folder), &mut install),
            _ => Err("Usage: install-update <folder> | --back | --repair".into()),
        }
    }

    fn only_one() -> Result<File, String> {
        let failed = |e: std::io::Error| format!("The update could not start ({e}).");
        std::fs::create_dir_all(apply::KEPT).map_err(failed)?;
        let path = Path::new(apply::KEPT).join("lock");
        let lock = OpenOptions::new().write(true).create(true).truncate(false).open(path).map_err(failed)?;
        lock.try_lock().map_err(|_| "Tenfoot is already installing an update.")?;
        Ok(lock)
    }

    /// With nothing of the person's own settings.
    fn root_command(program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .env("DEBIAN_FRONTEND", "noninteractive")
            .current_dir("/")
            .stdin(Stdio::null());
        command
    }

    fn install(package: &Path, how: apply::How) -> Result<(), String> {
        let back = match how {
            apply::How::Newer => false,
            apply::How::Back => true,
            apply::How::Again => return dpkg_install(package),
        };
        apt_install(package, back).or_else(|_| {
            // A package the new version needs may be newer than the lists on this PC.
            let _ = root_command("/usr/bin/apt-get").args(["update", "-o", "DPkg::Lock::Timeout=120"]).output();
            apt_install(package, back)
        })
    }

    /// For a half-installed package only: apt refuses to do anything while there is one, and what it needs was
    /// installed before its files were touched.
    fn dpkg_install(package: &Path) -> Result<(), String> {
        let mut command = root_command("/usr/bin/dpkg");
        let out = command.args(["--force-confold", "--install"]).arg(package).output();
        let out = out.map_err(|e| format!("dpkg could not start ({e})."))?;
        if out.status.success() {
            return Ok(());
        }
        eprintln!("{}", String::from_utf8_lossy(&out.stderr).trim());
        Err("Linux could not finish the update. Is another program installing something, or is the disk full?".into())
    }

    /// apt rather than dpkg: it also brings a package a new version needs, and refuses before it changes anything.
    fn apt_install(package: &Path, back: bool) -> Result<(), String> {
        let mut command = root_command("/usr/bin/apt-get");
        command.args(["install", "--yes", "--no-install-recommends", "--no-remove"]).args([
            "-o",
            "DPkg::Lock::Timeout=120",
            "-o",
            "Dpkg::Options::=--force-confold",
        ]);
        if back {
            command.arg("--allow-downgrades");
        }
        let out = command.arg(package).output().map_err(|e| format!("apt-get could not start ({e})."))?;
        if out.status.success() {
            return Ok(());
        }
        eprintln!("{}", String::from_utf8_lossy(&out.stderr).trim());
        Err("Linux could not install the update. Is another program installing something, or is the disk full?".into())
    }
}
