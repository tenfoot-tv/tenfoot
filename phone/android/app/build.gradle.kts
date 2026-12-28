plugins {
    id("com.android.application")
}

// Tenfoot's own version, so the app and the TV say the same one. Android updates an app only to a higher number.
val tenfoot = Regex("^version = \"(\\d+)\\.(\\d+)\\.(\\d+)\"", RegexOption.MULTILINE)
    .find(rootProject.file("../../crates/launcherd/Cargo.toml").readText())!!.groupValues.drop(1).map { it.toInt() }

android {
    namespace = "tv.tenfoot.remote"
    compileSdk = 36

    defaultConfig {
        applicationId = "tv.tenfoot.remote"
        minSdk = 26
        targetSdk = 36
        versionCode = tenfoot[0] * 1_000_000 + tenfoot[1] * 1_000 + tenfoot[2]
        versionName = tenfoot.joinToString(".")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
}
