# Messenger

Messenger desktop is a Tauri 2 application that opens Messenger.com in the
system webview.

## Requirements

- Node.js and npm
- Rust and Cargo
- Tauri platform prerequisites (WebView2 and Microsoft C++ Build Tools on
  Windows; Xcode command-line tools on macOS)

## Development

```bash
npm install
npm start
```

The Tauri host and native window behavior are in `src-tauri/`. The Messenger
page customizations are injected from `src/messenger-init.js`.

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
- About window with app version
- Voice and video calls use the microphone and camera permissions provided by
  the operating system webview

The webview's native permission flow is used for camera and microphone access.
If access is denied, enable it for Messenger in the operating system privacy
settings, then retry the call.

## Testing

```bash
npm test
```

The previous Electron updater and Electron-specific permission dialogs have not
been carried over. Tauri updates require signed update artifacts and a
configured public key; set those up before enabling automatic updates for
releases. The native dock/taskbar numeric badge is not currently reproduced;
the unread count remains available in the window title and tray tooltip. Verify
camera and microphone prompts on each target OS when testing a packaged build.
