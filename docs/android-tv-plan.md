# Tenfoot on Android TV: the plan

The aim is the same Tenfoot as on a PC, feature for feature. Where Android does not allow something, the closest
match is named in [`port-checklist.md`](port-checklist.md). This is a port of its own: Windows and Linux do not wait
for it.

## What it is

- One app (`launcher/android`, package `tv.tenfoot.launcher`), no second program. It shows the same screens as
  `tenfoot.exe`: the same Slint files and the same Rust core. Slint draws them with Skia on the graphics chip there;
  its Android half offers no software renderer.
- Android 8 (API 26) or later, 64-bit and 32-bit ARM, because many cheap TV boxes still run 32-bit.
- The daemon's work moves behind the same link the PC's window uses (`DaemonLink`): an `AndroidLink` inside the app
  answers the messages of `docs/contracts.md`. The screens do not change.
- A thin Java class does what Rust cannot reach safely: list and start apps, media sessions, the file picker.

## Steps

1. **First test: the app starts and shows home** on an Android TV 16 test device, with the sample link. The remote's
   arrows, OK and Back work. **Done in the emulator on 26 December 2026** (Android TV 16, x86_64, software graphics):
   home, Settings, leaving with Home and coming back. Not yet run on a real TV or box, nor on an ARM processor.
   Slint passes no gamepad or play/pause buttons on, so step 2 brings a small key handler of our own.
2. **Apps:** list what Android TV shows itself (`LEANBACK_LAUNCHER`, then ordinary apps under "show all"), with their
   banners and icons; start one; come back with Home when Tenfoot is the home app.
3. **Rows, settings, looks, backup:** the config files move into the app's own folder; the shared core already reads
   and writes them.
4. **Home app:** the `HOME` category lets a person choose Tenfoot as the TV's home screen. Some makers' TVs (Google TV
   most of all) block that choice; there Tenfoot is an ordinary app.
5. **Now playing:** Android's media sessions, after the person allows "notification access" once.
6. **Films, music and pictures:** Android's media list and the system's own file picker, played inside the app.
7. **Websites** open in Android's own web view or an installed browser. Streaming services have their own TV apps, which
   play in better quality than a website.
8. **Phone remote:** the page works while Tenfoot is in front. It cannot press buttons in other apps (below).
9. **Real devices**, then signing and a store listing. The maintainer signs and publishes.

## What Android does not allow

| On a PC | On Android TV | Closest match |
|---|---|---|
| Close another app | Only the system or the person may | Open the app's own page in Android's settings, where "Force stop" is |
| Bring home back over any app with any button | Only the real Home button, and only for the home app | Be the home app |
| Read the remote while another app is in front | Not without an accessibility service | An optional service, off by default. **The maintainer decides**: it can see much of what happens on the TV, and opinions on it differ |
| Turn off or restart the TV | Only the system | The power button of the remote |
| Move the pointer or type into other apps from the phone | Only an accessibility service or a system app | The phone remote controls Tenfoot itself |
| Make another app full screen | Not needed: TV apps are full screen | none |
| Listen to other apps' sound for the visualizer | Only with a recording prompt each time, and apps may refuse | The visualizer moves to Tenfoot's own music |
| Install programs | The store, or a package file after a prompt | Open the app's page in the store |

## Building it

`launcher/android/README.md` has the commands. Building needs the Android SDK and NDK and Rust's Android targets, no
Gradle. The app is signed with a throwaway debug key: such a build is for testing only.
