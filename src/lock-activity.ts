import { invoke } from '@tauri-apps/api/core';

const host = window.location.hostname.toLowerCase();
const isMessengerHost = host === 'messenger.com'
    || host.endsWith('.messenger.com')
    || host === 'facebook.com'
    || host.endsWith('.facebook.com');

if (window.top === window && isMessengerHost) {
    let lastUpdate = 0;
    const recordActivity = () => {
        const now = Date.now();
        if (now - lastUpdate < 2000) return;
        lastUpdate = now;
        void invoke('record_lock_activity').catch((error: unknown) => {
            console.error('Could not update application lock activity:', error);
        });
    };

    for (const eventName of ['pointerdown', 'keydown', 'wheel', 'touchstart', 'input']) {
        window.addEventListener(eventName, recordActivity, { capture: true, passive: true });
    }
}
