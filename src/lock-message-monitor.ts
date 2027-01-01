import { invoke } from '@tauri-apps/api/core';

function getUnreadCount(): number {
    const match = document.title.match(/^\s*\((\d+)\)/);
    return match ? Number(match[1]) : 0;
}

async function observeUnreadMessages(): Promise<void> {
    const hostname = window.location.hostname.toLowerCase();
    if (
        hostname !== 'messenger.com'
        && !hostname.endsWith('.messenger.com')
    ) {
        return;
    }

    let previousUnreadCount = getUnreadCount();
    const reportUnreadCount = () => {
        const unreadCount = getUnreadCount();
        if (unreadCount === previousUnreadCount) return;
        previousUnreadCount = unreadCount;
        void invoke('update_lock_unread_count', { unreadCount }).catch((error: unknown) => {
            console.error('Could not update lock-screen message count:', error);
        });
    };

    reportUnreadCount();
    const observer = new MutationObserver(reportUnreadCount);
    observer.observe(document.head ?? document.documentElement, {
        childList: true,
        subtree: true,
        characterData: true,
    });
    window.addEventListener('beforeunload', () => observer.disconnect(), { once: true });
}

if (window.top === window) {
    void observeUnreadMessages();
}
