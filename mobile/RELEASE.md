# Releasing Yaklet for phones

## Choose a deployment

The shared app starts with **Scan QR code** and a server address field. Leave
`YAKLET_API` and `YAKLET_WEB` unset, including in user Gradle properties.
Deploy the web Worker with its API binding and the matching server on trusted
HTTPS. Verify discovery, sign-in and WebSocket upgrades using the
[connection guide](README.md#connecting-a-phone). The QR code shares only
the web origin. Users confirm the domain and sign in separately.

For a local preview with no preset server, run
`YAKLET_GENERIC=1 mobile/ios/simulator.sh "$IOS_ID"` or
`(cd mobile/android && ./gradlew :app:assembleDebug -PYAKLET_GENERIC=true)`.
Use fresh simulator data so a previously selected server is not restored.

Chat works without push. Direct [native push](../docs/native-push.md) needs
server credentials matching the installed app. Independent operators who
want push should provision their own signed build, identifiers and provider
configuration. Update the identifiers in the project and release checks
together for a fork. Never share the publisher's private keys with tenants.
There is no shared push relay.

## Prepare the publisher

Confirm existing store records and signing history before distribution.
This checkout uses `chat.yaklet.Yaklet` on iOS and `chat.yaklet.mobile` on
Android. Configure these environment variables in a protected build job.

| Setting | Value |
| --- | --- |
| `YAKLET_VERSION` | Three numbers such as 1.0.0 |
| `YAKLET_BUILD` | Increasing positive build number |
| `YAKLET_PRIVACY_URL` | Public HTTPS privacy policy |
| `YAKLET_DELETE_URL` | Distinct HTTPS page where an account holder can initiate deletion |
| `YAKLET_TEAM_ID` | Apple developer team with signing identities and profiles installed in Xcode |
| `YAKLET_KEYSTORE`, `YAKLET_KEY_ALIAS` | Absolute path to the Android upload keystore and alias |
| `YAKLET_STORE_PASSWORD`, `YAKLET_KEY_PASSWORD` | Passwords supplied by the build secret manager |
| `YAKLET_FIREBASE_CLIENT` | Absolute path to the public Android Firebase client JSON for the release package |

The store packaging script expects the push-enabled Android configuration.
A self-hosted build without Firebase can use Gradle directly. Keep signing
files and service credentials outside the repository. Configure the Apple
push capability and verify the production entitlement in the exported build.

The app links to publisher-provided pages from Account. The publisher must
operate the deletion flow and verify the user and deployment before deleting
data. For multiple operators, route users to the correct server without
passing session credentials in URLs. Test completion with disposable
accounts. Verify retention policies, required disclosures and support contacts
for every supported deployment.

## Build locally

Use Node, JDK 17 with Android SDK 36, or macOS with Xcode and the appropriate
Apple developer account. Run from the repository root. Run only the commands
for your target platform.

```sh
node --test mobile/release.test.mjs
node mobile/release.mjs android
node mobile/release.mjs android --build
node mobile/release.mjs ios
node mobile/release.mjs ios --build
```

Without `--build` the script checks inputs only. It cannot validate account
ownership, network reachability or deletion behavior. Android runs release
lint, signs the bundle and compares the signer with the upload certificate.
iOS archives the app, checks its signature and privacy manifest, then exports
a local App Store Connect IPA. Look in
`mobile/build/<platform>-<version>-<build>/` for the artifact and SHA-256
checksum. Move a previous output directory before retrying the same build.
No command uploads an artifact.

## Verify before making a release public

1. Review privacy labels and Data Safety answers against the deployed system
   and SDKs. Verify the publisher links, store artwork and review login.
2. Distribute through TestFlight and Play internal testing. On a real iPhone
   and Android phone test clean installation and upgrade with two accounts.
3. Scan a hosted and a self-hosted code. Try manual entry, an invalid code,
   camera denial, sign-out and server switching. Confirm sessions and content
   stay isolated across operators.
4. Exercise private channels, replies, edits, attachments and reconnect with
   a second phone, browser and desktop. Verify membership changes and logout.
5. Test microphone and camera consent, speaker and headset audio, calls over
   Wi-Fi and cellular, and interruption recovery. Verify background delivery,
   mute and revocation using the [push checklist](../docs/native-push.md).
6. Record device models, OS versions, build hashes and results. Resolve any
   failures before submitting for review.
