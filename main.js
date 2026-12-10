const {
    app,
    BrowserWindow,
    nativeImage,
    Menu,
    MenuItem,
    Tray,
    session,
    dialog,
    ipcMain,
    shell,
    systemPreferences,
} = require('electron');
const fs = require('fs');
const path = require('path');
const { updateBadge } = require('./src/badge');
const { openFacebookHandler } = require('./src/handlers/open-facebook-handler');
const { getUnreadMessageCounter } = require('./src/handlers/get-unread-message-counter');
const { switchChat } = require('./src/handlers/switch-chat');
const { overrideChatTitleClick } = require('./src/handlers/override-chat-title-clicker');
const {
    createMediaPermissionManager,
    isTrustedAppOrigin
} = require('./src/media-permissions');
const styleMessages = require('./src/handlers/styles/messages');
const { autoUpdater } = require('electron-updater');

// Performance switches for WebKit / Chromium
app.commandLine.appendSwitch('enable-gpu-rasterization');
app.commandLine.appendSwitch('enable-zero-copy');
app.commandLine.appendSwitch('ignore-gpu-blocklist');
app.commandLine.appendSwitch('disable-software-rasterizer');

// Configure autoUpdater
autoUpdater.autoDownload = true;
autoUpdater.allowPrerelease = false;

autoUpdater.on('checking-for-update', () => {
    console.log('Checking for update...');
});
autoUpdater.on('update-available', (info) => {
    console.log('Update available:', info);
});
autoUpdater.on('update-not-available', (info) => {
    console.log('Update not available:', info);
});
autoUpdater.on('error', (err) => {
    console.log('Error in auto-updater:', err);
});
autoUpdater.on('download-progress', (progressObj) => {
    let log_message = "Download speed: " + progressObj.bytesPerSecond;
    log_message = log_message + ' - Downloaded ' + progressObj.percent + '%';
    log_message = log_message + ' (' + progressObj.transferred + "/" + progressObj.total + ")";
    console.log(log_message);
});
autoUpdater.on('update-downloaded', (info) => {
    console.log('Update downloaded');
});

let win;
let lastMediaGuidanceAt = 0;
let lastMediaGuidanceKey = '';

const getMediaSettingsUrl = (mediaType) => {
    if (process.platform === 'darwin') {
        return mediaType === 'audio'
            ? 'x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone'
            : 'x-apple.systempreferences:com.apple.preference.security?Privacy_Camera';
    }
    if (process.platform === 'win32') {
        return mediaType === 'audio'
            ? 'ms-settings:privacy-microphone'
            : 'ms-settings:privacy-webcam';
    }
    return '';
};

const getMediaLabel = (mediaTypes) => {
    if (mediaTypes.includes('audio') && mediaTypes.includes('video')) {
        return 'microphone and camera';
    }
    if (mediaTypes.includes('video')) {
        return 'camera';
    }
    if (mediaTypes.includes('audio')) {
        return 'microphone';
    }
    return 'microphone or camera';
};

const showMessageBox = async (options) => win && !win.isDestroyed()
    ? dialog.showMessageBox(win, options)
    : dialog.showMessageBox(options);

const shouldShowMediaGuidance = (mediaTypes) => {
    const guidanceKey = [...mediaTypes].sort().join(',');
    const now = Date.now();
    const lastMediaTypes = lastMediaGuidanceKey.split(',');
    const overlapsLastGuidance = mediaTypes.some((mediaType) =>
        lastMediaTypes.includes(mediaType)
    );
    if (
        (guidanceKey === lastMediaGuidanceKey || overlapsLastGuidance)
        && now - lastMediaGuidanceAt < 1500
    ) {
        return false;
    }
    lastMediaGuidanceKey = guidanceKey;
    lastMediaGuidanceAt = now;
    return true;
};

const showMediaGuidance = async ({ reason, mediaTypes, status }) => {
    if (!shouldShowMediaGuidance(mediaTypes)) {
        return;
    }

    const mediaLabel = getMediaLabel(mediaTypes);
    const settingsText = process.platform === 'darwin'
        ? 'Open System Settings > Privacy & Security to enable access, then retry the call in Messenger.'
        : 'Open Windows Settings > Privacy & security to enable desktop app access, then retry the call in Messenger.';
    const detail = reason === 'status-error' || reason === 'os-unavailable'
        ? `Messenger could not verify ${mediaLabel} access. ${settingsText}`
        : `Messenger cannot use the ${mediaLabel} because access is ${status || 'blocked'}. ${settingsText}`;
    const settingsButton = `Open ${mediaTypes.length > 1 ? 'Settings' : getMediaLabel(mediaTypes)} Settings`;
    const result = await showMessageBox({
        type: 'warning',
        title: 'Media access unavailable',
        message: `${getMediaLabel(mediaTypes)} access is unavailable`,
        detail,
        buttons: [settingsButton, 'Not now'],
        defaultId: 0,
        cancelId: 1,
        noLink: true
    });

    if (result.response === 0) {
        const settingsUrl = getMediaSettingsUrl(mediaTypes[0]);
        if (settingsUrl) {
            await shell.openExternal(settingsUrl);
        }
    }
};

const mediaPermissionManager = createMediaPermissionManager({
    platform: process.platform,
    systemPreferences,
    showGuidance: showMediaGuidance
});

const gotTheLock = app.requestSingleInstanceLock();

if (!gotTheLock) {
    app.quit();
    return;
}

const reattachChatTitleOverride = async () => {
    if (!win || win.isDestroyed()) {
        return;
    }

    try {
        await overrideChatTitleClick(win);
    } catch (err) {
        console.error('Failed to override chat title click:', err);
    }
};


app.whenReady().then(() => {
    mediaPermissionManager.registerSession(session.defaultSession);

    const splash = new BrowserWindow({
        width: 400,
        height: 500,
        transparent: true,
        frame: false,
        alwaysOnTop: false,
        icon: nativeImage.createFromPath(path.join(app.getAppPath(), 'assets/icon.png'))
    });
    splash.loadFile('splash.html');

    win = new BrowserWindow({
        width: 1000,
        height: 800,
        show: false, // hide initially
        icon: nativeImage.createFromPath(path.join(app.getAppPath(), 'assets/icon.png')),
        autoHideMenuBar: true,
        webPreferences: {
            contextIsolation: true,
            nodeIntegration: false,
            backgroundThrottling: false,
            preload: path.join(__dirname, 'src/messenger-preload.js')
        },
        session: session.defaultSession
    });
    win.loadURL('https://www.messenger.com');
    // win.loadURL('https://www.facebook.com/messages');
    win.webContents.on('did-finish-load', async () => {
        try {
            await installMediaErrorReporter();
        } catch (err) {
            console.error('Failed to install media error reporter:', err);
        }

        try {
            await styleMessages(win);
        } catch (err) {
            console.error('Failed to inject custom styles:', err);
        }

        try {
            await reattachChatTitleOverride();
        } catch (err) {
            console.error('Failed to override chat title click:', err);
        }

        if (splash && !splash.isDestroyed()) {
            splash.destroy();
            win.show();
        }

        // Check for updates
        autoUpdater.checkForUpdatesAndNotify();
    });

    win.on('close', (event) => {
        event.preventDefault();
        win.hide();
    });

    const tray = new Tray(
        nativeImage.createFromPath(
            path.join(app.getAppPath(), 'assets/icon.png')
        ).resize({ width: 16, height: 16 })
    );
    // Determine current login item setting (used for the tray menu checkbox)
    const loginSettings = app.getLoginItemSettings ? app.getLoginItemSettings() : { openAtLogin: false };
    const startWithWindowsChecked = !!loginSettings.openAtLogin;
    const contextMenu = Menu.buildFromTemplate([
        {
            label: 'Start with Windows',
            type: 'checkbox',
            visible: process.platform === 'win32',
            checked: startWithWindowsChecked,
            click: (menuItem) => {
                try {
                    app.setLoginItemSettings({
                        openAtLogin: menuItem.checked,
                        path: process.execPath,
                        args: []
                    });
                } catch (err) {
                    console.error('Failed to update login item settings:', err);
                }
            }
        },
        {
            label: 'Show App', click: () => {
                win.show();
                win.focus();
            }
        },
        {
            label: 'About', click: () => {
                createAboutWindow();
            }
        },
        { type: 'separator' },
        {
            label: 'Quit', click: () => {
                win.destroy();
                tray.destroy();
                app.quit();
            }
        }
    ]);
    tray.setContextMenu(contextMenu);
    tray.on('click', () => {
        win.show();
        win.focus();
    });

    const onSaveImage = async function (params) {
        try {
            const imageUrl = params.srcURL;
            let buffer;

            if (imageUrl.startsWith('blob:')) {
                // Fetch blob inside renderer process
                const base64 = await win.webContents.executeJavaScript(`
                    (async () => {
                        const res = await fetch("${imageUrl}");
                        const blob = await res.blob();

                        return await new Promise((resolve) => {
                            const reader = new FileReader();
                            reader.onloadend = () => {
                                resolve(reader.result.split(',')[1]);
                            };
                            reader.readAsDataURL(blob);
                        });
                    })();
                `);

                buffer = Buffer.from(base64, 'base64');
            } else {
                // normal URL
                const res = await fetch(imageUrl);
                const arrayBuffer = await res.arrayBuffer();
                buffer = Buffer.from(arrayBuffer);
            }

            const { filePath } = await dialog.showSaveDialog({
                defaultPath: 'image.png'
            });

            if (filePath) {
                fs.writeFileSync(filePath, buffer);
            }
        } catch (err) {
            console.error('Save image failed:', err);
        }
    }

    win.webContents.on('context-menu', (event, params) => {
        const menu = new Menu();
        if (params.selectionText) {
            menu.append(new MenuItem({ label: 'Copy', role: 'copy' }));
        }
        if (params.isEditable) {
            menu.append(new MenuItem({ label: 'Cut', role: 'cut' }));
            menu.append(new MenuItem({ label: 'Paste', role: 'paste' }));
            menu.append(new MenuItem({ label: 'Select All', role: 'selectall' }));
        }
        if (params.hasImageContents) {
            menu.append(new MenuItem({ label: 'Save Image', click: () => onSaveImage(params) }));
        }
        if (menu.items.length > 0) {
            menu.popup();
        }
    });

    // Create Application Menu
    const appMenu = Menu.buildFromTemplate([
        {
            label: 'File',
            submenu: [
                { label: 'Show App', click: () => win.show() },
                { type: 'separator' },
                { label: 'Quit', role: 'quit' }
            ]
        },
        {
            label: 'Edit',
            submenu: [
                { role: 'undo' },
                { role: 'redo' },
                { type: 'separator' },
                { role: 'cut' },
                { role: 'copy' },
                { role: 'paste' },
                { role: 'selectAll' }
            ]
        },
        {
            label: 'View',
            submenu: [
                { role: 'reload' },
                { role: 'forceReload' },
                { role: 'toggleDevTools' },
                { type: 'separator' },
                { role: 'resetZoom' },
                { role: 'zoomIn' },
                { role: 'zoomOut' },
                { type: 'separator' },
                { role: 'togglefullscreen' }
            ]
        },
        {
            label: 'Help',
            submenu: [
                {
                    label: 'About',
                    click: () => {
                        createAboutWindow();
                    }
                }
            ]
        }
    ]);
    Menu.setApplicationMenu(appMenu);

    function createAboutWindow() {
        const aboutWin = new BrowserWindow({
            width: 400,
            height: 450,
            resizable: false,
            frame: false,
            transparent: true,
            webPreferences: {
                preload: path.join(__dirname, 'src/about-preload.js'),
                contextIsolation: true,
                nodeIntegration: false
            },
            icon: nativeImage.createFromPath(path.join(app.getAppPath(), 'assets/icon.png')),
            alwaysOnTop: true,
            modal: true,
            parent: win
        });

        aboutWin.loadFile(path.join(__dirname, 'src/about.html'));
        aboutWin.once('ready-to-show', () => {
            aboutWin.show();
            aboutWin.webContents.send('version', app.getVersion());
        });
    }

    ipcMain.on('open-external', (event, url) => {
        shell.openExternal(url);
    });

    ipcMain.on('media-access-error', (event, error) => {
        const senderUrl = event.senderFrame && event.senderFrame.url
            ? event.senderFrame.url
            : win.webContents.getURL();
        if (
            event.sender !== win.webContents
            || !isTrustedAppOrigin(senderUrl)
            || !mediaPermissionManager
        ) {
            return;
        }

        showGetUserMediaError(error).catch((err) => {
            console.error('Failed to show media access error:', err);
        });
    });

    win.webContents.on('before-input-event', (event, input) => {
        if (input.control && input.type === 'keyDown') {
            const digit = parseInt(input.key);
            if (!isNaN(digit) && digit >= 1 && digit <= 9) {
                event.preventDefault();
                switchChat(win, digit - 1);
            }
        }
    });

    win.webContents.setWindowOpenHandler(openFacebookHandler);

    win.webContents.on('will-navigate', (event, url) => {
        try {
            const parsedUrl = new URL(url);
            const domain = parsedUrl.hostname;

            if (parsedUrl.protocol === 'about:') {
                return;
            }

            // Handle Facebook's outward link redirection
            if (domain === 'l.facebook.com' || domain === 'lm.facebook.com') {
                const urlParam = parsedUrl.searchParams.get('u');
                if (urlParam) {
                    event.preventDefault();
                    require('electron').shell.openExternal(urlParam);
                    return;
                }
            }

            const isMessenger = domain.includes('messenger.com');
            const isFacebook = domain.includes('facebook.com');
            const path = parsedUrl.pathname;

            // Allow login, checkpoint, and messages paths to navigate within the app
            const isAllowedPath = path.startsWith('/messages') || path.startsWith('/login') || path.startsWith('/checkpoint') || path === '/';

            // Navigate externally if not a messenger/facebook domain, or if it's a facebook domain but not an allowed path
            if (!isMessenger && (!isFacebook || !isAllowedPath)) {
                event.preventDefault();
                require('electron').shell.openExternal(url);
            }
        } catch (err) {
            console.error('Error handling navigation:', err);
        }
    });

    win.webContents.on('did-navigate-in-page', async () => {
        await reattachChatTitleOverride();
    });

    win.webContents.on('page-title-updated', async (event, title) => {
        try {
            const unreadMessageCounter = await getUnreadMessageCounter(win);
            updateBadge(app, win, tray, unreadMessageCounter);
        } catch (err) {
            console.error('Failed to update unread message counter:', err);
        }
    });

    updateBadge(app, win, tray, 0); // Initialize badge
});

const installMediaErrorReporter = () => win.webContents.executeJavaScript(`
    (() => {
        if (
            !navigator.mediaDevices
            || typeof navigator.mediaDevices.getUserMedia !== 'function'
            || navigator.mediaDevices.__messengerErrorReporterInstalled
        ) {
            return false;
        }

        const originalGetUserMedia = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
        navigator.mediaDevices.getUserMedia = async (constraints = {}) => {
            try {
                return await originalGetUserMedia(constraints);
            } catch (error) {
                const handledErrors = [
                    'NotAllowedError',
                    'NotFoundError',
                    'NotReadableError',
                    'SecurityError'
                ];
                if (handledErrors.includes(error && error.name)) {
                    const mediaTypes = [];
                    if (constraints.audio) mediaTypes.push('audio');
                    if (constraints.video) mediaTypes.push('video');
                    window.messengerPermissions?.reportMediaError({
                        name: error.name,
                        message: error.message,
                        mediaTypes
                    });
                }
                throw error;
            }
        };
        Object.defineProperty(navigator.mediaDevices, '__messengerErrorReporterInstalled', {
            value: true
        });
        return true;
    })();
`);

const showGetUserMediaError = async (error) => {
    if (!error || typeof error !== 'object') {
        return;
    }

    const mediaTypes = Array.isArray(error.mediaTypes)
        ? error.mediaTypes.filter((type) => type === 'audio' || type === 'video')
        : [];
    const mediaLabel = getMediaLabel(mediaTypes);
    const commonDetail = 'After correcting the problem, retry the call in Messenger.';

    const messages = {
        NotAllowedError: `Permission to use the ${mediaLabel} was denied. Open system privacy settings and allow Messenger desktop access. ${commonDetail}`,
        NotFoundError: `No ${mediaLabel} was found. Connect or enable the device, then retry the call.`,
        NotReadableError: `The ${mediaLabel} is unavailable or is being used by another application. Close the other application and retry the call.`,
        SecurityError: `The call could not access the ${mediaLabel} because the browser context is not secure.`
    };

    if (!Object.hasOwn(messages, error.name)) {
        return;
    }

    if (!shouldShowMediaGuidance(mediaTypes)) {
        return;
    }

    const result = await showMessageBox({
        type: 'error',
        title: 'Call could not start',
        message: `${mediaLabel} is unavailable`,
        detail: messages[error.name],
        buttons: error.name === 'NotAllowedError' ? ['Open Settings', 'Not now'] : ['OK'],
        defaultId: 0,
        cancelId: error.name === 'NotAllowedError' ? 1 : 0,
        noLink: true
    });

    if (result.response === 0 && error.name === 'NotAllowedError') {
        const settingsUrl = getMediaSettingsUrl(mediaTypes[0]);
        if (settingsUrl) {
            await shell.openExternal(settingsUrl);
        }
    }
};

app.on('second-instance', () => {
    if (win) {
        win.show();
        win.focus();
    }
});
