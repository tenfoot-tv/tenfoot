# Tenfoot installer

One per-user NSIS installer for the Rust build: `tenfoot.exe` (Slint), `launcherd.exe`, `launcherctl.exe`
and their files (plan-amendments, "Installer" and "Windows updater, signed"). No admin rights, no WebView2.
Built on the build PC, never on the Wyse. Releases: `docs/releasing.md`.

## Why NSIS

- The owner's plan names it ("One signed NSIS installer").
- It builds without installing anything: `installer\get-nsis.ps1` downloads the portable NSIS 3.13 zip into
  `.tools\` (gitignored), checks its pinned SHA-256 and unpacks it. No admin rights, nothing system-wide.
- Per-user installs (`RequestExecutionLevel user`, `%LOCALAPPDATA%\Programs\Tenfoot`), a silent mode (`/S`)
  for the updater, small installers (LZMA) and a tiny stub (about 50 KB): it fits the disk budget.
- Free (zlib licence), scriptable, and Authenticode signing of the uninstaller and installer is built in
  (`!uninstfinalize`, `!finalize`). Inno Setup would also do; WiX needs the .NET SDK and makes MSIs, which
  are heavier to make per-user.

## Build

1. `npm run dist -- -TenfootOnly` builds the programs and prepares the stage folder `dist\tenfoot\`
   (add `-Installer` to also run step 3, `-Release` for a release, `-Voice` for speech recognition).
2. Once: `powershell -NoProfile -ExecutionPolicy Bypass -File installer\get-nsis.ps1`.
3. `powershell -NoProfile -ExecutionPolicy Bypass -File installer\build.ps1` builds
   `dist\Tenfoot-Setup-<version>.exe` and the updater's manifest `dist\tenfoot-update.json`.
   - The version is launcherd's (`crates\launcherd\Cargo.toml`); another `-Version` is refused, because the
     updater compares the two.
   - `-Release` refuses the placeholder release key; `-DryRun` checks and prints the `makensis` command.
   - `-TestBuild` makes `dist\tenfoot-testbuild-<version>.exe`: no registry, no shortcut, no other program
     stopped or started. Only for install/uninstall checks into a temporary folder on a build PC; never
     publish it.
   - Every check prints `MISSING: <what>  How to fix: <how>`.

### Signing (Authenticode, optional)

| Variable | Meaning |
|---|---|
| `TENFOOT_SIGN_PFX` + `TENFOOT_SIGN_PASSWORD` | a `.pfx` file and its password (the password stays in the environment) |
| `TENFOOT_SIGN_THUMBPRINT` | or: a certificate in the user's certificate store |
| `TENFOOT_SIGN_TIMESTAMP` | optional timestamp server (default `http://timestamp.digicert.com`) |

`signtool.exe` (Windows SDK) signs the three programs, then the uninstaller and the installer. Without a
certificate the build prints **Signing: OFF … UNSIGNED** and SmartScreen warns when the installer is run by
hand. This is separate from the updater's minisign signature (`docs/releasing.md`), which is always needed.

## Stage folder

| Path in `dist\tenfoot\` | From |
|---|---|
| `tenfoot.exe` | `launcher/slint` (package `tenfoot-ui`), release build; fonts built in |
| `launcherd.exe`, `launcherctl.exe` | `cargo build --release -p launcherd` |
| `setup\*.ps1`, `setup\SetupCommon.psm1` | `scripts\setup\` (the component checks and installs the daemon runs) |
| `resources\icons\*.svg`, `resources\catalog.json` | `resources\` (tile icons, the app library) |
| `themes\default\wallpapers\*.jpg`, `themes\default\LICENSES.md` | `themes\default\` (found next to `tenfoot.exe`) |
| `licenses\OFL-*.txt` | the fonts' licences (`launcher\slint\ui\fonts\`) |

## What it does

**Install** (`%LOCALAPPDATA%\Programs\Tenfoot`, or `/D=<folder>`):
- checks what it needs: 64-bit Windows 10 or 11 (stops otherwise), Windows PowerShell 5.1 (warns: the setup
  wizard's checks need it). Each gap is a `MISSING:` line in the details, in `%TEMP%\Tenfoot-install.log`
  (silent installs too) and in a message box (not in silent mode);
- stops a running Tenfoot (updates), keeps this installer and the previous version's in `versions\` (for "go
  back"), copies the files, writes `tenfoot-version.txt`, the uninstall entry
  (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tenfoot`) and a Start menu shortcut;
- the last page's "Start Tenfoot setup now" runs `launcherd.exe --setup`. A silent install does not.

**Update mode** (`/S /UPDATE /D=<folder>`, run by launcherd's updater): the same, silent, then starts
`launcherd.exe` again, also when the install failed.

**Uninstall** (`Uninstall Tenfoot.exe`, `/S` for silent, `/PURGE` to also remove settings), in this order:
1. `launcherctl shell off` and `launcherctl autolaunch off`;
2. a safety net for a broken daemon: removes this user's Winlogon `Shell` value, `Run` entries and
   scheduled tasks that still point into the install folder (acceptance test T22). Shell Launcher needs an
   administrator; the uninstaller says so if `launcherctl` could not confirm;
3. stops `launcherd.exe` and `tenfoot.exe`, removes the files (with `versions\`), the shortcut, the registry
   entries and the updater's downloads (`%LOCALAPPDATA%\tv-launcher\updates`);
4. asks whether to delete the settings, apps and sign-ins (`%APPDATA%\tv-launcher`,
   `%LOCALAPPDATA%\tv-launcher`): kept by default and in silent mode, removed with `/PURGE`.

The uninstaller refuses to delete a folder whose name is not `Tenfoot`.

## Needs a device test

- T21: install on a fresh account, run the wizard, skip two steps, restart halfway.
- T22: uninstall with shell mode and autolaunch on, sign out and in: Explorer is back, nothing starts.
- Update mode on the Wyse: the daemon starts the installer, leaves, and Tenfoot comes back on the new
  version; in shell mode and from the scheduled task too (the installer must outlive the daemon).
- Signed build: SmartScreen and the signature on the uninstaller.

## Linux

`installer/linux/build-deb.sh` makes a package for Debian 13, Ubuntu 24.04 and newer from a finished release build
(`dist/tenfoot_<version>_amd64.deb`; `installer/add-linux-package.mjs` puts it under the release's one signature). Everything goes to `/usr/lib/tenfoot`, laid out as on Windows. It adds
Tenfoot to the menu, and a "Tenfoot" session to the sign-in screen for a computer that is only a TV box. `install-update` in the
same folder installs signed updates (`docs/releasing.md`, "On Linux"). Needs a device test: installing it, starting that
session, updating in it, and signing out by closing Tenfoot.
