plugins {
    id("com.android.application")
}

// "<versionName> <versionCode>" from scripts/android-release.py, the one place that does the sum
// (major * 1,000,000 + minor * 1,000 + patch, with a test). -PsonostuneVersion=X.Y.Z is for the test builds in CI
// that need rising versions; a release never sets it, and the release workflow checks the APK against Cargo.toml.
// Asked when a variant's manifest is made, not while the project is read, and a debug build that can't get an answer (no
// python3, or a version such as 0.6.0-rc.1 that has no version code) takes a fixed low version instead. Only a release build fails.
fun versionFor(release: Boolean): Pair<String, Int> {
    val args = mutableListOf("python3", "-I", rootProject.file("../scripts/android-release.py").path, "version")
    providers.gradleProperty("sonostuneVersion").orNull?.let { args += listOf("--from", it) }
    var why = "it did not run"
    try {
        val run = providers.exec {
            commandLine(args)
            isIgnoreExitValue = true
        }
        val out = run.standardOutput.asText.get().trim()
        if (run.result.get().exitValue == 0 && out.split(" ").size == 2) {
            val parts = out.split(" ")
            return Pair(parts[0], parts[1].toInt())
        }
        why = (out + " " + run.standardError.asText.get()).trim()
    } catch (e: Exception) {
        why = e.message ?: e.toString()
    }
    if (release) throw GradleException("A release build needs its version from Cargo.toml, and scripts/android-release.py gave none: $why")
    return Pair("0.0.0-debug", 1)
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
        // the real version is set per variant below
        versionCode = 1
        versionName = "0.0.0-debug"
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
        // The release id is plain nl.itsrene.tune. This build is not signed here: the release workflow aligns it and signs it
        // with apksigner, with a key that only that job can read. A build on a computer gives app-release-unsigned.apk.
        release {
            isDebuggable = false
            // code shrinking: proguard-rules.pro keeps what Rust and the system look up by name
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    packaging {
        jniLibs {
            // libraries stay stored in the APK and are used from it, which also keeps them aligned to 16 KB pages
            useLegacyPackaging = false
        }
    }

    // The Rust library comes from cargo-ndk, which writes it to src/main/jniLibs.
    // The debug build is signed with Android's debug key by default.
}

// from Cargo.toml, so every release installs over the one before it (see versionFor above); a provider, so nothing runs
// for a task that does not need it
androidComponents {
    onVariants { variant ->
        val release = variant.buildType == "release"
        val version = providers.provider { versionFor(release) }
        variant.outputs.forEach { output ->
            output.versionCode.set(version.map { it.second })
            output.versionName.set(version.map { it.first })
        }
    }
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
