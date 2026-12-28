# Cove for Android

Cove on a phone, made for the Galaxy Z Flip: installs and starts the games that have an Android version, and is a
remote for Cove on your PC (Settings > Phone remote there). Kotlin and Jetpack Compose; the look follows iiSU's two
screens: a picture above, tiles below, split at the fold when the phone stands half open.

Build: `gradlew assembleRelease` (JDK 21+, Android SDK path in `local.properties`) -> `app/build/outputs/apk/release/app-release.apk`.
It's signed with this PC's `~/.android/debug.keystore`: keep that file, an update only installs over the app when it's signed with the same key.

- The game list is the launcher's own `games.json`; `app/src/main/assets/android.json` lists the ids that have an Android build.
- `app/src/main/assets/phone-games.json` holds the games that are only in the phone app (the 3DS ones), with their setup steps. Games with the same `Repo` share one installed app.
- `friends-server.txt` (not in the repository) goes into the app when it's there.
- Layouts: `Shape` in `MainActivity.kt` (open, cover screen, sideways). Cover-screen widget: `PcWidget.kt`.
