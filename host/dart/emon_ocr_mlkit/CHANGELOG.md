## 0.0.0-dev

- Android: the plugin no longer declares its own Android Gradle Plugin and Kotlin (no `buildscript` classpath, no `allprojects` repositories); it builds with the app's, which fixed the `DefaultAndroidSourceSet_Decorated cannot be cast to AndroidLibrarySourceSet` configuration failure on Flutter 3.44 (issue #1). Needs AGP 8.9.1 or newer.
- Android: Kotlin and Java both target JVM 17 when the build runs on JDK 21.
- README and CHANGELOG added; no API change.

## 0.3.0-preview.1

- First preview.
