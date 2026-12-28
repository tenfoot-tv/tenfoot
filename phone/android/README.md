# Tenfoot Remote for Android

The TV's own phone remote page (`crates/launcherd/assets/phone.html`) in a small app, with the two things a browser
does not give that page: aiming the pointer by turning the phone, and the phone's volume keys. It has no page of its
own except the start screen (same colours, fields and buttons, copied by hand), asks for no permission beyond the network and vibration, and opens home network
addresses only (`Tv.java`).

Once the TV has allowed this phone, the app connects by itself over an encrypted connection (`Door.java`; the TV's
side, with the pairing explained, is `crates/launcherd/src/supervisor/phone_door.rs`). It keeps the TV's key and its
certificate's fingerprint in its own private storage, which is not backed up. To run this code against the real
server, start `cargo test -p launcherd --lib a_phone_in_java -- --ignored`, then the tests below with
`TENFOOT_DOOR=47815`.

The page opened with four digits is not encrypted, so anyone on the network could change it on its way. The app
therefore asks in its own windows whether to pair, whether the TV shows the same number, and names the TV that would be
replaced; the functions it gives to pages (`MainActivity.Phone`) trust or forget no TV by themselves.

Build it with JDK 17 or newer and the Android SDK (platform 36), from this folder:

    gradle testDebugUnitTest assembleDebug

The app lands in `app/build/outputs/apk/debug/`. That build is signed with a debug key, for testing only.
