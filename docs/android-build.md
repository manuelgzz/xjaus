# Android build (experimental)

The Android package uses the existing Tauri 2 runner and the shared web interface. Windows and Linux continue to use the Electron desktop runner. Android support is currently an arm64 debug APK intended for installation and evaluation; it is not a signed release build or a claim of device-level streaming validation.

## Build

Install Node.js 24, Java 17, Android SDK platform 35, Android build-tools 35.0.0, NDK 28.2.13676358, and the Rust target `aarch64-linux-android`. Then run:

```sh
npm ci
npm run tauri -- android init --ci
npm run build:android
```

The dedicated CI workflow is [android-build.yml](../.github/workflows/android-build.yml); it runs for Android-relevant source changes and can also be started manually from GitHub Actions.

The APK is produced under `src-tauri/gen/android/app/build/outputs/apk/`. The generated Android project is build output and is not committed.

The project keeps Xbox authentication in memory for the current app session. Signing in again after restarting the app is expected. A successful APK compilation verifies the package build, not Xbox service eligibility, WebRTC behavior on every device, or controller compatibility.
