# Messenger

A basic Electron application for Messenger.

## Getting Started

1. Install dependencies: `npm install`
2. Run the app: `npm start`

## Development

- Main process: `main.js`

## Building the App

### Prerequisites
- Node.js and npm installed
- electron-builder configured (already included)

### Build for Distribution (Windows & macOS)

```bash
npm run dist
```

This creates installers in the `dist/` directory:
- **Windows**: MSI installer
- **macOS**: DMG installer

### Build with Publish (CI/CD)

```bash
npm run build
```

This builds and publishes to configured distribution channels.

## Supported Targets

- **Windows**: MSI installer
- **macOS**: DMG installer

## Features

- Messenger.com integration in Electron
- Tray icon with quick access menu
- Show/Hide window functionality
- Clear Cache and temporary data
- Message badge counter from page title
- Voice and video calls using the computer's microphone and camera

## Calls

Messenger voice and video calls use the microphone and camera permissions provided
to the Messenger website. The app allows those permissions only for HTTPS
Messenger and Facebook domains. Audio-only calls request only the microphone;
video calls request the microphone and camera.

On macOS, approve each request in the system dialog. If access was previously
denied, open System Settings > Privacy & Security and enable Messenger under
Microphone and Camera as needed. On Windows, enable microphone and camera access
for desktop applications in Settings > Privacy & security. After changing a
system permission, retry the call in Messenger.

Permission failures are shown in the app instead of failing silently. Messages
distinguish denied access, missing devices, devices in use, and insecure
contexts.

## Testing

Run the automated permission-policy tests:

```bash
npm test
```

System privacy prompts must also be verified manually in development and in a
packaged application: first audio call, first video call, denied microphone,
denied camera, and retrying after enabling access in system settings.
