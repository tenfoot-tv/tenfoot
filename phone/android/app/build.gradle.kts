plugins {
    id("com.android.application")
}

android {
    namespace = "tv.tenfoot.remote"
    compileSdk = 36

    defaultConfig {
        applicationId = "tv.tenfoot.remote"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.3.0"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
}
