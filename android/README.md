# MuleNet for Android

The Jetpack Compose interface uses deep navy surfaces, mint for primary actions and identity details, and amber for disconnected or sample states. The original MuleNet mark combines an angular M with three connected nodes.

- **Messages** opens the inbox with search, unread filtering, and account-ID entry.
- **Conversation** shows incoming and outgoing messages, delivery states, a disappearing-message timer selector, and Android’s photo picker.
- **Mesh** shows the Bluetooth, relay, and packet queue status surfaces.
- **Identity** shows a clearly marked sample QR and a copyable sample account ID.

The app runs an in-memory demo. It does not create identities, encrypt, send, or persist sample messages. The photo picker displays a selection state without reading the image bytes or saving its URI. The QR encodes a sample ID. The timer demonstrates the after-read setting without scheduling deletion of demo content.

## Build

Use JDK 17 or newer and Android SDK 35 with Build Tools 35.0.0. From `android/`, run `./gradlew :app:assembleDebug`. The debug APK is written to `app/build/outputs/apk/debug/app-debug.apk`. The minimum supported version is Android 8.0. Android Studio provides Compose previews for all four screens.
