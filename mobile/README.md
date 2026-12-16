# Yaklet on mobile

The iOS 17+ client uses SwiftUI. The Android 9+ client uses Kotlin and Jetpack Compose.
Both sign in to the same Yaklet service and use its live connection for channels, DMs,
threads, edits, deletes, reactions, pins and private saves. The session is kept in
Keychain on iOS and encrypted using Android Keystore on Android.

Use the workspace menu for knowledge, support, workflows, integrations and settings.
Inbox, file search, checklists, attachments, scheduling, message actions and the DM call
screen also open inside the app using the deployed Yaklet web UI. The plus button
keeps the current thread selected. Server permissions apply to every client.
For opt-in APNs and FCM alerts, follow the [native push setup](../docs/native-push.md). Calls and recording depend on
WebView capabilities and device permissions.

See the [release checklist](RELEASE.md) for signed builds, required publisher settings and device verification.

## Local setup

Run [the development server](../README.md#run-it-locally) from the repository root.
Keep the API on port 8787 and the web UI on 3000. Debug builds offer local
Dev Team sign-in on the default API. Choose Ana on one device and Bob on the other.
You can also sign in by email. Use a separate simulator or emulator for each account.

### iOS

Open [Yaklet.xcodeproj](ios/Yaklet.xcodeproj) in Xcode, choose the Yaklet scheme
and an iOS 17 or later simulator. Run the scheme, or use Product → Test for the
UI smoke test. The test expects a fresh debug install and the local service.

A second build path uses the selected Xcode SDK and Swift compiler directly.
With a booted simulator, run the following from the repository root. Set
`IOS_ID` to the device UDID shown by `xcrun simctl list devices booted`.

```sh
mobile/ios/simulator.sh "$IOS_ID"
xcrun simctl launch --terminate-running-process "$IOS_ID" chat.yaklet.Yaklet.debug
```

The script only produces a simulator app. Set `SIMCTL` to an absolute simctl
executable if it lives outside the active developer directory.

### Android

Use Android Studio or JDK 17 with the Android SDK, platform 36, platform tools and
a booted emulator. Set `ANDROID_HOME` and put `adb` on PATH. Set `ANDROID_SERIAL`
to the emulator serial from `adb devices`. Repeat the reverse and install steps
for each additional emulator.

```sh
cd mobile/android
./gradlew :app:assembleDebug :app:assembleDebugAndroidTest :app:lintDebug
adb -s "$ANDROID_SERIAL" reverse tcp:8787 tcp:8787
adb -s "$ANDROID_SERIAL" reverse tcp:3000 tcp:3000
adb -s "$ANDROID_SERIAL" install -r app/build/outputs/apk/debug/app-debug.apk
adb -s "$ANDROID_SERIAL" install -r app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb -s "$ANDROID_SERIAL" shell am start -n chat.yaklet.mobile.debug/chat.yaklet.mobile.MainActivity
```

To exercise sign-in, channel posting and threaded replies through Compose, run
the following with a clean local install. The test leaves a sample thread.

```sh
adb -s "$ANDROID_SERIAL" shell am instrument -w -r \
  -e class 'chat.yaklet.mobile.ConversationTest#channelAndReply' \
  chat.yaklet.mobile.debug.test/androidx.test.runner.AndroidJUnitRunner
```

## Repeatable two-device test

Use disposable local devices. The test posts synthetic messages in #general and
a DM, then deletes its own messages on success. It can switch local simulator
accounts. Android uses the instrumentation APK and should be signed out or
already using the expected account. The first argument is Ana, the second Bob.
Each can be an Android emulator serial or an iOS Simulator UDID.

For each iOS device, opt in to the simulator test driver first. The normal
Xcode target excludes this driver. Run from the repository root.

```sh
YAKLET_FIXTURE=1 mobile/ios/simulator.sh "$IOS_ID"
xcrun simctl launch --terminate-running-process "$IOS_ID" chat.yaklet.Yaklet.debug
node mobile/pair.mjs "$IOS_ID" "$ANDROID_SERIAL"
```

The script starts and stops Android instrumentation. It compares message IDs,
authors and delivery counts on both devices, opens a thread, edits the reply,
checks a reaction, pin and private save, reconnects, verifies deletion and
exchanges DMs both ways. iOS invokes the same session methods used by SwiftUI.
Android types into the Compose composer and uses the chat model for other actions.
This test does not exercise every tap, actual media capture or an external service.
Reinstall with `mobile/ios/simulator.sh "$IOS_ID"` to remove the test driver.

## Connecting a phone

A single store build supports the hosted service and self-hosted companies.
Open the workspace in a browser and choose **Connect phone**. In the mobile
app choose **Scan QR code** or type the same server address. Check the domain
before confirming. Sign in with your email code or sign-in link. To change
deployments, sign out, then choose **Change server**. The code contains only
the web origin and conveys no membership or account access.

The web Worker serves `/.well-known/yaklet.json` and forwards the limited
`/mobile/v1` routes to its bound API, including WebSocket upgrades. Deploy
the current web Worker and API together and allow these paths on your reverse
proxy. Use HTTPS with a certificate trusted by the phone. The discovery
probe confirms protocol compatibility. Only the user or organization can
verify that the displayed host belongs to the intended company. A QR code
shown on localhost is for simulators only.

To exercise the decoders on disposable local devices, use the debug APKs
and iOS test build described above. From the repository root run

```sh
node web/test/phone-qr.mjs "$IOS_ID" "$ANDROID_SERIAL"
node mobile/pair.mjs "$IOS_ID" "$ANDROID_SERIAL"
```

The first command signs out local test users and feeds a generated PNG into
the decoders. The second verifies messaging through the gateway. Separately
check camera focus, permission denial and a printed QR code on real devices.

## Optional company builds

To preselect a deployment, set `YAKLET_API` and `YAKLET_WEB` to the trusted HTTPS origins for the API and
web deployment of the same company. Use origins without a path or query. The
workspace view authenticates to the web origin, so use a host you control.
Release builds have no default server. In Xcode set the two user-defined
build settings on the app target and configure your signing team. For Android,
supply the two Gradle properties, for example from `mobile/android`:

```sh
./gradlew :app:assembleRelease -PYAKLET_API=https://api.example.com -PYAKLET_WEB=https://chat.example.com
```

Without signing settings the resulting APK is unsigned. Configure release signing before distribution.
Validate sign-in, permissions and media on real devices with your own deployment.
