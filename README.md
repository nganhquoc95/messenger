# Messenger

Messenger desktop is a Tauri 2 application that opens Messenger.com in the
system webview.

## Requirements

- Node.js and npm
- Rust 1.100.0 and Cargo (selected by `rust-toolchain.toml`)
- Tauri platform prerequisites (WebView2 and Microsoft C++ Build Tools on
  Windows; Xcode command-line tools on macOS)

## Development

```bash
npm install
npm start
```

The Tauri host and native window behavior are in `src-tauri/`. Messenger's
TypeScript scripts are in `src/`; the build script recursively discovers and
bundles each `.ts` file for injection during Tauri dev/build commands.
`frontend/` contains the local About window assets.

## Build

```bash
npm run build
```

Tauri writes release bundles under `src-tauri/target/release/bundle`. Windows
builds target MSI and NSIS installers; macOS builds target DMG.

## Features

- Messenger.com in a native Tauri webview with persistent webview data
- Tray menu to show, hide, or quit the app; closing the main window hides it
- Single-instance behavior and Windows start-at-login toggle
- External links open in the system browser; Messenger and Facebook login/message
  pages remain in-app
- `Ctrl+1` through `Ctrl+9` switches to the corresponding chat
- Messenger layout adjustments and conversation-title behavior
- Unread count in the native window title and tray icon/tooltip
- Taskbar attention when Messenger's unread title count increases while the
  app window is unfocused or minimized; attention clears when the window regains
  focus. The remote Tauri capability is restricted to Messenger origins and the
  focus/minimize/attention APIs.
- About window with app version
- Voice and video calls use the microphone and camera permissions provided by
  the operating system webview
- Optional application lock with an Argon2id PIN/password, OS credential-store
  settings, inactivity and focus-loss locking, startup locking, and progressive
  delays after incorrect unlock attempts. Open **Security Settings** from the
  system tray menu to configure it; the lock screen replaces the Messenger
  document while locked.
- While locked, a hidden Messenger monitor continues to detect unread title
  changes and shows only a generic new-message count on the lock screen.

The webview's native permission flow is used for camera and microphone access.
If access is denied, enable it for Messenger in the operating system privacy
settings, then retry the call.

Application lock credentials and settings are stored in the Windows Credential
Manager or macOS Keychain. The password hash is never returned to the frontend.
The lock-on-startup option relocks the app on every launch; if the app was
already locked when it exited, that locked state is also retained. An
“Immediately” timeout locks when the app has no focused window. Security
settings are available from the tray while unlocked.

## Testing

```bash
npm test
```

To exercise the application lock, open **Security Settings** in the tray,
enable it with a PIN/password of at least four characters, and test manual,
idle, focus-loss, and restart locking. The automatic timeout is evaluated by
the native host, while Messenger activity is reported through a command that
grants no access to credential or settings commands.

The previous Electron updater and Electron-specific permission dialogs have not
been carried over. Tauri updates require signed update artifacts and a
configured public key; set those up before enabling automatic updates for
releases. The native dock/taskbar numeric badge is not currently reproduced;
the unread count remains available in the window title and tray tooltip. Verify
camera and microphone prompts on each target OS when testing a packaged build.
