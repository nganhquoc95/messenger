import {
    getCurrentWindow,
    UserAttentionType,
} from '@tauri-apps/api/window';

type TauriWindow = ReturnType<typeof getCurrentWindow>;

export async function createMessageAttentionController(
    appWindow: TauriWindow = getCurrentWindow(),
) {
    let disposed = false;
    let attentionRequested = false;
    let pendingOperation = Promise.resolve();

    const enqueue = (operation: () => Promise<void>) => {
        const result = pendingOperation.then(operation);
        pendingOperation = result.then(() => undefined, () => undefined);
        return result;
    };

    const clearAttention = async () => {
        await appWindow.requestUserAttention(null);
        attentionRequested = false;
    };

    const unlistenFocus = await appWindow.onFocusChanged(({ payload }) => {
        if (payload) {
            void enqueue(clearAttention).catch((error: unknown) => {
                console.error('Could not clear taskbar attention after focus:', error);
            });
        }
    });

    return {
        notifyNewMessage: () => enqueue(async () => {
            if (disposed) return;

            const [focused, minimized] = await Promise.all([
                appWindow.isFocused(),
                appWindow.isMinimized(),
            ]);

            if (!focused || minimized) {
                if (!attentionRequested) {
                    await appWindow.requestUserAttention(
                        UserAttentionType.Informational,
                    );
                    attentionRequested = true;
                }
            } else if (attentionRequested) {
                await clearAttention();
            }
        }),
        dispose: async () => {
            disposed = true;
            await unlistenFocus();
            await enqueue(clearAttention);
        },
    };
}

function getUnreadCount(): number {
    const match = document.title.match(/^\s*\((\d+)\)/);
    return match ? Number(match[1]) : 0;
}

async function observeMessengerMessages(): Promise<void> {
    const hostname = window.location.hostname.toLowerCase();
    if (
        hostname !== 'messenger.com'
        && !hostname.endsWith('.messenger.com')
    ) {
        return;
    }

    let previousUnreadCount = getUnreadCount();
    const controller = await createMessageAttentionController();
    if (document.readyState === 'loading') {
        await new Promise<void>((resolve) => {
            document.addEventListener('DOMContentLoaded', () => resolve(), { once: true });
        });
    }

    const observer = new MutationObserver(() => {
        const unreadCount = getUnreadCount();
        if (unreadCount > previousUnreadCount) {
            void controller.notifyNewMessage().catch((error: unknown) => {
                console.error('Could not notify about a new Messenger message:', error);
            });
        }
        previousUnreadCount = unreadCount;
    });

    observer.observe(document.head ?? document.documentElement, {
        childList: true,
        subtree: true,
        characterData: true,
    });

    window.addEventListener('beforeunload', () => {
        observer.disconnect();
        void controller.dispose().catch((error: unknown) => {
            console.error('Could not reset Messenger taskbar attention:', error);
        });
    }, { once: true });
}

if (window.top === window && !window.__messengerAttentionInstalled) {
    window.__messengerAttentionInstalled = true;
    void observeMessengerMessages().catch((error: unknown) => {
        window.__messengerAttentionInstalled = false;
        console.error('Could not initialize Messenger taskbar attention:', error);
    });
}

declare global {
    interface Window {
        __messengerAttentionInstalled?: boolean;
    }
}
