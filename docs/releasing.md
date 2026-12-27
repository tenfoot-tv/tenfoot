# Releasing Tenfoot (the owner's steps)

Tenfoot updates itself from this repository's GitHub releases (docs/plan-amendments.md, "Windows updater,
signed"). A TV installs an update only when the release's manifest carries a signature made with **your
private key**, and the installer's size and SHA-256 match that manifest. The matching public key is built
into `launcherd`. Nobody else (not GitHub, not an agent, not a stolen GitHub account) can make a TV install
something without your private key.

## Once: make the release key (offline)

1. Get minisign (by Frank Denis) on a PC you trust: the Windows build from
   <https://github.com/jedisct1/minisign/releases> (check its signature as the page says).
2. Make the key pair, with a strong password:

   ```
   minisign -G -E -p tenfoot-release.pub -s tenfoot-release.key
   ```

   `-E` matters: minisign 2.0 makes a post-quantum SLH-DSA key by default (its public key starts with
   `untrusted comment: minisign2`), and Tenfoot's updater checks Ed25519 signatures only.

3. Keep `tenfoot-release.key` **offline** (a USB stick in a drawer, plus a second copy elsewhere), never in
   the repository, never on the Wyse, never in a cloud folder. Losing it means TVs can no longer be updated
   automatically (they would need a manual reinstall with a new key); leaking it means someone could sign an
   update. If it leaks: make a new pair, ship a release signed with the **old** key that carries the **new**
   public key, and stop using the old one.
4. Put the public key in: replace the whole of `crates/launcherd/src/update/release-key.pub` with the
   contents of `tenfoot-release.pub` (two lines: `untrusted comment: minisign public key ...` and the key).
   Commit and push it (it is public by design).
5. Check: `cargo test -p launcherd update::key` passes, and `launcherctl update status` on a build made from
   it shows `"canUpdate": true`.

Until step 4, every build has the placeholder: it says `canUpdate: false`, never checks for updates, and
`npm run dist -- -Release` stops with `MISSING: the release signing key ...`.

## Every release

1. **Version.** Raise the version in `crates/launcherd/Cargo.toml` (the updater compares it), and keep
   `crates/core/Cargo.toml`, `launcher/slint/Cargo.toml` and `package.json` the same. Use `x.y.z` (digits
   only). A TV updates only to a higher version. In `CHANGELOG.md`, rename "## Unreleased" to
   "## x.y.z (date)": the installer build copies that section into the manifest's `notes`, which
   Settings, Updates shows as "What's new" (signed with the rest; no section means no notes).
2. **Build** on the build PC (never on the Wyse):

   ```
   npm run dist -- -TenfootOnly -Release
   ```

   (add `-Voice` for speech recognition). This builds `tenfoot.exe`, `launcherd.exe` and `launcherctl.exe`,
   refuses the placeholder key, stages `dist\tenfoot\`, builds `dist\Tenfoot-Setup-<x.y.z>.exe` (signed with
   your code-signing certificate if `TENFOOT_SIGN_*` is set, see `installer/README.md`) and writes
   `dist\tenfoot-update.json`: `{schema: 1, version, file, size, sha256}` of that installer.
   If `.tools\nsis-3.13` is missing, run `installer\get-nsis.ps1` first.
3. **Add the Linux package.** On Ubuntu 24.04 (inside Windows is fine: `wsl -d Ubuntu`), from the same commit:

   ```
   cargo build --release -p tenfoot-ui -p launcherd
   sh installer/linux/build-deb.sh
   ```

   This makes `dist/tenfoot_<x.y.z>_amd64.deb`. Then, on the build PC:

   ```
   node installer\add-linux-package.mjs <path to that .deb>
   ```

   It copies the package into `dist` and adds its name, size and SHA-256 to `tenfoot-update.json`, so the one
   signature below covers both systems. **Every release needs both files from 0.3.0 on:** a Linux TV reads the same
   latest release, and without the package it says that this version has none for it.
4. **Sign the manifest** with your private key (offline: copy `tenfoot-update.json` to the PC with the key if
   needed; only the small manifest is signed, not the installer):

   ```
   minisign -S -m dist\tenfoot-update.json -x dist\tenfoot-update.json.minisig -s tenfoot-release.key
   ```

   This writes `dist\tenfoot-update.json.minisig`. Do not edit the manifest afterwards.
5. **Check before publishing** (offline, with the key built into the new launcherctl):

   ```
   dist\tenfoot\launcherctl.exe update verify dist
   ```

   It must say `Signature: good`, and that the size and SHA-256 match for the installer and for the Linux package.
6. **Publish** a GitHub release with the tag **`v<x.y.z>`** (exactly, e.g. `v0.3.0`), marked as the latest
   release, with these four files attached under exactly these names:
   - `Tenfoot-Setup-<x.y.z>.exe`
   - `tenfoot_<x.y.z>_amd64.deb`
   - `tenfoot-update.json`
   - `tenfoot-update.json.minisig`

   For example: `gh release create v0.3.0 dist\Tenfoot-Setup-0.3.0.exe dist\tenfoot_0.3.0_amd64.deb dist\tenfoot-update.json dist\tenfoot-update.json.minisig --title "Tenfoot 0.3.0" --notes "..."`.
   TVs read `releases/latest/download/tenfoot-update.json` and its `.minisig`, then download the installer
   from `releases/download/v<x.y.z>/`. A pre-release or draft is not "latest" and is not offered.
7. **Try it on the Wyse** before telling anyone: Settings, "Check for updates", then install; Tenfoot
   restarts on the new version. `launcherctl update status` shows it.

## What a TV does with it

- Settings, "Check for updates" (or `launcherctl update check`), or the automatic check at most once a day
  when it is switched on (off by default): fetch the manifest and signature, check the signature with the
  built-in key, and if the version is newer download the installer to `%LOCALAPPDATA%\tv-launcher\updates\`.
  A bad signature, size or hash: refused and deleted.
- Install only at home with no app open (an automatic one also waits for 10 minutes without a button press):
  the installer runs silently (`/S /UPDATE`), Tenfoot stops, the files are replaced, Tenfoot starts again.
- The installer keeps itself and the previous version's installer in `<install folder>\versions\`. If the new
  screen fails to start 3 times in a row, Tenfoot goes back to the previous version on its own and the
  automatic check skips the version it went back from. "Go back to the previous version" in Settings (or
  `launcherctl update rollback`) does the same by hand.

### On Linux

- The same check, signature and key. The package lands in the `updates` folder of Tenfoot's settings
  (`~/.config/tv-launcher/updates`), with the signed manifest beside it.
- Installing needs the administrator's rights, so a small program of its own does it: `/usr/lib/tenfoot/install-update`,
  started through polkit. The person at the screen isn't asked for a password; someone connected from elsewhere is
  refused. It trusts nothing it is given: it copies the files where only the administrator can write, then checks the
  signature, the size, the SHA-256, the package's name and that the version is newer, all by itself, and only then
  lets apt install that one package.
- It keeps the installed package and the one before in `/var/lib/tenfoot/versions` for "Go back to the previous
  version". The first version, installed by hand, can't be gone back to until one update has passed.
- Afterwards the daemon replaces itself with the new one in the same process, so a Tenfoot session stays open.

## Code signing (separate, optional)

The minisign signature protects the update path. A Windows code-signing certificate (Authenticode) is a
different thing: it stops SmartScreen warnings when someone runs the installer by hand. See
`installer/README.md`, "Signing". Without one the build says `UNSIGNED` and still works.
