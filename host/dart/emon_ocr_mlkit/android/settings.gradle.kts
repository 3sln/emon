// Used only when this plugin is built on its own (CI, `./gradlew tasks` in this directory). A consuming app ignores this file and
// builds the plugin with its own AGP and Kotlin versions.
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
    plugins {
        id("com.android.library") version "9.3.1"
    }
}

dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "emon_ocr_mlkit"
