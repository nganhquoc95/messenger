# Messenger

A Tauri desktop app for Messenger.com. The Rust backend owns the window, tray,
media-permission policy, updater and native dialogs; the webview loads
Messenger.com and a small initialization script applies the app's page
customisations.

## Getting Started

1. Install dependencies: `npm install`
2. Run the app: `npm start`

The app requires Node.js 20+ and Rust. On Windows, WebView2 is required (it is
present on current Windows 10/11 installations). The Tauri CLI is a dev
dependency, so `npx tauri` is available after `npm install`.

## Development

- Rust backend: `src-tauri/src/lib.rs` (windows, tray, menus, updater, media
  guidance, context menu, save image)
- Renderer customisations: `src/main-init.js` (copy post, hide "Open App",
  redirect the Messages tab to Profile, suppress click-through while selecting
  text, unread counter)
- Media permission policy: `src-tauri/src/media.rs`
- Badge/tray icons: `src-tauri/src/badge.rs` and `src-tauri/icons/badges/`
- Windows windows: `src/frontend/splash.html`, `src/frontend/about.html`
- Build configuration: `src-tauri/tauri.conf.json`,
  `src-tauri/Cargo.toml`, `copy-dist.js`

`npm start` runs `tauri dev` with hot reload for the frontend and rebuilds the
Rust backend on changes.

## Building the App

### Prerequisites

- Node.js 20+ and npm
- Rust (MSVC toolchain recommended; the project also builds with the GNU
  toolchain and MinGW-w64/LLVM when that toolchain is active)
- WebView2 (Windows)
- NSIS and WiX are handled by Tauri's bundler (bundled or downloaded)

### Build installers locally (Windows)

```bash
npm run dist
```

This builds both NSIS and MSI installers, signs them, copies the installer
and signature files into `dist/`, and writes a `latest.json` updater manifest
that points at the GitHub release assets. `npm run dist` does not publish; run
`npm run build` or the release workflow to create that release and upload the
artifacts.

### Build and publish (CI/release)

```bash
npm run build
```

This builds the installers and publishes them to the configured updater endpoint
(`https://github.com/nganhquoc95/messenger/releases/latest/download/latest.json`).

Publishing requires the Tauri updater signing key:

- `TAURI_SIGNING_PRIVATE_KEY` (key contents) or
  `TAURI_SIGNING_PRIVATE_KEY_PATH` (path to the key file)
- optionally `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`

The public key is committed in `tauri.conf.json`. Keep the private key out of
source control; CI should provide it through secrets.

## Supported Targets

- **Windows**: NSIS and MSI installers

The app currently targets Windows; macOS/Linux bundling is not configured.

## Features

- Messenger.com integration in a Tauri webview
- Tray icon with a show/app, about, start-with-Windows and quit menu
- Show/Hide window behaviour (closing the main window hides it)
- Red-dot tray/window indicator and badge counter from the unread indicator/page title
- Copy post, hide "Open App" buttons, redirect the Messages tab to Profile,
  and suppress click-through while selecting text
- Voice and video calls using the computer's microphone and camera
- Automatic updates through the Tauri updater

## Calls

Messenger voice and video calls use the microphone and camera permissions
provided to the Messenger website. The app allows those permissions only for
HTTPS Messenger and Facebook domains. Audio-only calls request only the
microphone; video calls request the microphone and camera.

On macOS, approve each request in the system dialog. If access was previously
denied, open System Settings > Privacy & Security and enable Messenger under
Microphone and Camera as needed. On Windows, enable microphone and camera access
for desktop applications in Settings > Privacy & security. After changing a
system permission, retry the call in Messenger.

Permission failures are shown in the app instead of failing silently. Messages
distinguish denied access, missing devices, devices in use, and insecure
contexts.

## Testing

Run the Rust permission-policy and unit tests:

```bash
npm test
```

System privacy prompts must also be verified manually in development and in a
packaged application: first audio call, first video call, denied microphone,
denied camera, and retrying after enabling access in system settings.