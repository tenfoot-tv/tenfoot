# Tenfoot on Android TV

One app with the same screens as on a PC. The plan and what Android does not allow: `docs/android-tv-plan.md`.
Today it is a first test: it starts, shows the home screen with sample tiles and follows the remote. It does not start
other apps yet.

Build a test app (Android SDK with NDK, build-tools and platform 36; a JDK 17 or newer in `JAVA_HOME`, such as the
`jbr` folder of Android Studio; Rust's target for the processor):

    rustup target add aarch64-linux-android
    node launcher/android/build.mjs aarch64

Processors: `aarch64` and `armv7` for TV boxes, `x86_64` for the emulator. Add `--release` for a small, fast one.
The app lands in `target/android/<processor>/` and is signed with a throwaway debug key: for testing only.
