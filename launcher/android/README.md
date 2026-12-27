# Tenfoot on Android TV

One app with the same screens as on a PC. The plan and what Android does not allow: `docs/android-tv-plan.md`.
It lists the TV's own apps, puts them on the home screen, opens them, and updates itself. What is still missing:
`docs/port-checklist.md`.

Build a test app (Android SDK with NDK, build-tools and platform 36; a JDK 17 or newer in `JAVA_HOME`, such as the
`jbr` folder of Android Studio; Rust's target for the processor):

    rustup target add aarch64-linux-android
    node launcher/android/build.mjs aarch64

Processors: `aarch64` and `armv7` for TV boxes, `x86_64` for the emulator. Add `--release` for a small, fast one.
The app lands in `target/android/<processor>/` and is signed with a throwaway debug key: for testing only. A release for
every TV is one package: `docs/releasing.md`.

32-bit TVs (`armv7`) can't be built yet: Slint draws with Skia here, and Skia has no ready-made 32-bit ARM file for
Android, so it would have to be built from its source first. Many cheap boxes and sticks run 32-bit Android, also on a
64-bit chip. Until then a release is `build.mjs aarch64`, and Android refuses to install it on those TVs.
