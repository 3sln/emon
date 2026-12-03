group = "com.threesln.emon_ocr_mlkit"
version = "0.0.0-dev"

// No buildscript classpath and no repositories here, on purpose: a Flutter plugin builds with the AGP and Kotlin of the app that
// consumes it (a second AGP in this project's classloader breaks the app's Android DSL, issue #1). settings.gradle.kts pins versions
// for building this plugin on its own; a consuming app ignores that file. Supported: AGP 8.9.1+ (compileSdk 36) with the app's Kotlin
// plugin (Flutter applies it here when AGP's built-in Kotlin is off; AGP 9 compiles the Kotlin itself).
plugins {
    id("com.android.library")
}

// WHICH RECOGNISERS AND WHICH VARIANT (see lib/emon_ocr_mlkit.dart). The app's android/gradle.properties says:
//   emonMlkitScripts=latin,chinese,japanese,korean,devanagari    (default: latin)
//   emonMlkitVariant=bundled | unbundled                          (default: bundled: the models are in the app; unbundled: Google Play services holds them)
val scripts = ((project.findProperty("emonMlkitScripts") as String?) ?: "latin").split(",").map { it.trim() }.filter { it.isNotEmpty() }
val unbundled = (project.findProperty("emonMlkitVariant") as String?) == "unbundled"
val mlkitVersion = "16.0.1"
val playServicesVersion = "19.0.1"

android {
    namespace = "com.threesln.emon_ocr_mlkit"

    compileSdk = 36

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") {
            java.srcDirs("src/main/kotlin", if (unbundled) "src/unbundled/kotlin" else "src/bundled/kotlin")
        }
    }

    defaultConfig {
        minSdk = 24
        buildConfigField("String", "EMON_MLKIT_SCRIPTS", "\"${scripts.joinToString(",")}\"")
        buildConfigField("String", "EMON_MLKIT_VERSION", "\"$mlkitVersion\"")
    }

    buildFeatures {
        buildConfig = true
    }
}

// The Kotlin JVM target follows compileOptions above (17): no `kotlin { }` block, whose accessor only exists when the Kotlin plugin
// is applied in this file's plugins block, and the app owns that.

dependencies {
    if (unbundled) {
        // the models live in Google Play services: about 260 KB each in the app, downloaded when first needed (ModelInstaller reports it)
        implementation("com.google.android.gms:play-services-mlkit-text-recognition:$playServicesVersion")
        scripts.filter { it != "latin" }.forEach { implementation("com.google.android.gms:play-services-mlkit-text-recognition-$it:16.0.1") }
        implementation("com.google.android.gms:play-services-base:18.5.0")
    } else {
        // the models are in the app: deterministic, offline, no Play services
        implementation("com.google.mlkit:text-recognition:$mlkitVersion")
        scripts.filter { it != "latin" }.forEach { implementation("com.google.mlkit:text-recognition-$it:$mlkitVersion") }
    }
    implementation("com.google.android.gms:play-services-tasks:18.2.0")
}
