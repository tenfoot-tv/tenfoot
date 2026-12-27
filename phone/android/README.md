# Tenfoot Remote for Android

The TV's own phone remote page (`crates/launcherd/assets/phone.html`) in a small app, with the two things a browser
does not give that page: aiming the pointer by turning the phone, and the phone's volume keys. It has no page of its
own except the start screen (same colours, fields and buttons, copied by hand), asks for no permission beyond the network and vibration, and opens home network
addresses only (`Tv.java`).

Build it with JDK 17 or newer and the Android SDK (platform 36), from this folder:

    gradle testDebugUnitTest assembleDebug

The app lands in `app/build/outputs/apk/debug/`. That build is signed with a debug key, for testing only.
