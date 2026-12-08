plugins {
    id("com.android.application")
}

android {
    // the id is permanent once people install the app
    namespace = "nl.itsrene.tune"
    compileSdk = 37

    defaultConfig {
        applicationId = "nl.itsrene.tune"
        minSdk = 26
        // 37: Android 17, with the local network permission (#43)
        targetSdk = 37
        versionCode = 1
        versionName = "0.0.0-spike"
    }

    // lint runs in the android-spike workflow and prints to the log; it does not fail the build yet (#43)
    lint {
        abortOnError = false
        textReport = true
        textOutput = file("stdout")
    }

    buildFeatures {
        // BuildConfig.DEBUG: the launch address is only read in debug builds
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildTypes {
        // debug builds install next to a release build
        debug {
            applicationIdSuffix = ".debug"
        }
    }

    // The Rust library comes from cargo-ndk, which writes it to src/main/jniLibs.
    // The debug build is signed with Android's debug key by default.
}

// Kotlin 1.8 folded the jdk7 and jdk8 add-ons into the main library, and one
// of the androidx libraries still asks for the old ones: they would clash.
configurations.all {
    exclude(group = "org.jetbrains.kotlin", module = "kotlin-stdlib-jdk7")
    exclude(group = "org.jetbrains.kotlin", module = "kotlin-stdlib-jdk8")
}

// the log of a test run lists each test, so a run that tested nothing shows
tasks.withType<Test>().configureEach {
    testLogging {
        events("passed", "skipped", "failed")
    }
}

dependencies {
    // GameActivity 4.4.0 is the version android-activity 0.6 supports.
    // Do not turn on prefab: android-activity builds the C glue itself.
    implementation("androidx.games:games-activity:4.4.0")
    // GameActivity builds on these, and the Java compiler needs to see them
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.core:core:1.16.0")
    // plain JVM tests (./gradlew testDebugUnitTest); org.json is a stub in the Android jar, so the real one is added
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
}
