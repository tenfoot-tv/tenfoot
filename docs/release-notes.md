**Tenfoot runs on Windows, Linux and Android TV. Linux and Android TV are betas:** they were tested on virtual machines and a simulated TV, not on real devices yet.

### Which file is for you

| Your device | File | What it needs |
|---|---|---|
| Windows PC | `Tenfoot-Setup-{V}.exe` | 64-bit Windows 10 or 11 |
| Linux PC (beta) | `tenfoot_{V}_amd64.deb` | Debian 13, Ubuntu 24.04 or newer, 64-bit Intel or AMD |
| Android TV (beta) | `tenfoot_{V}_android.apk` | Android TV 8 or newer, 64-bit Android on an ARM processor |
| Android phone, as the remote (optional) | `tenfoot-remote_{V}_phone.apk` | Android 8 or newer |

You don't need the two `tenfoot-update.json` files. Tenfoot uses them to check its updates.

### Install

**Already have Tenfoot?** Go to Settings → Updates → **Check for updates**, then install.

**Windows.** Run the file. Windows may show a SmartScreen warning because the installer isn't code-signed: choose **More info**, then **Run anyway**.

**Linux.** In the folder with the file:

```
sudo apt install ./tenfoot_{V}_amd64.deb
```

Then start Tenfoot from the menu. If the computer is only a TV box, choose **Tenfoot** on the sign-in screen instead.

**Android TV.**
1. Get the file onto the TV with a USB stick or a file manager app.
2. Open it there. Android asks you to allow unknown apps for the app you opened it with. Allow it, go back, and choose Install.
3. Open Tenfoot from your apps. Some TVs also let you choose it as the home screen.

**The phone remote** needs no app: on the TV, open Settings → Phone remote and scan the code. The app adds aiming by turning the phone, the phone's volume keys and, with Tenfoot on Windows, connecting by itself. The app does not update itself yet: install the newer file over it.

### New

{NEW}

### Known limits

- **Phone remote:** not tried on every phone yet. Connecting by itself works with Tenfoot on Windows only.
- **Android TV, 32-bit:** many cheaper boxes and sticks run 32-bit Android, even with a 64-bit chip. Tenfoot can't be installed on those yet; Android refuses the file.
- **Linux:** Tenfoot does not support Wayland desktops yet. Use its own session from the sign-in screen, or an X11 desktop. Tenfoot's own sounds don't play yet.
- **Linux, going back a version:** this works only after Tenfoot has updated itself twice. Until then, install the older file by hand.
- **Android TV:** music, films, files, games, websites, voice, sounds, your own background pictures and the phone remote are not part of it. You can't go back to an older version without removing Tenfoot first, which also removes its settings.
- There is no offline voice recognition in the Windows file.

The full list is in [CHANGELOG.md](https://github.com/tenfoot-tv/tenfoot/blob/v{V}/CHANGELOG.md).

Something wrong? [Open an issue](https://github.com/tenfoot-tv/tenfoot/issues).
