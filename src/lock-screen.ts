import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

interface LockStatus {
    enabled: boolean;
    locked: boolean;
    unreadCount: number;
}

let removeMessageListener: UnlistenFn | undefined;

function showError(message: string): void {
    const error = document.querySelector<HTMLElement>('#errorMessage');
    if (error) error.textContent = message;
}

function showUnreadMessageCount(unreadCount: number): void {
    const count = document.querySelector<HTMLElement>('#unreadMessageCount');
    if (!count) return;
    if (unreadCount <= 0) {
        count.textContent = '';
        count.hidden = true;
        return;
    }
    count.textContent = unreadCount === 1
        ? '1 new message received'
        : `${unreadCount} new messages received`;
    count.hidden = false;
}

async function initializeLockScreen(): Promise<void> {
    const form = document.querySelector<HTMLFormElement>('#unlockForm');
    const password = document.querySelector<HTMLInputElement>('#password');
    const submit = document.querySelector<HTMLButtonElement>('#unlockButton');
    const reveal = document.querySelector<HTMLButtonElement>('#revealPassword');
    if (!form || !password || !submit || !reveal) return;

    form.addEventListener('submit', async (event) => {
        event.preventDefault();
        if (submit.disabled) return;
        showError('');
        submit.disabled = true;
        submit.textContent = 'Unlocking…';
        try {
            await invoke('unlock_application', { password: password.value });
        } catch (error) {
            password.value = '';
            showError(String(error));
            password.focus();
            submit.disabled = false;
            submit.textContent = 'Unlock';
        }
    });

    try {
        const status = await invoke<LockStatus>('get_lock_state');
        if (!status.enabled || !status.locked) {
            showError('The lock state could not be verified. Close and reopen the application.');
            submit.disabled = true;
            return;
        }
        showUnreadMessageCount(status.unreadCount);
        removeMessageListener = await listen<{ unreadCount: number }>(
            'lock-new-message',
            (event) => showUnreadMessageCount(event.payload.unreadCount),
        );
    } catch (error) {
        showError(`Could not verify the lock state: ${String(error)}`);
        submit.disabled = true;
        return;
    }

    submit.disabled = false;
    submit.textContent = 'Unlock';
    reveal.addEventListener('click', () => {
        const showing = password.type === 'password';
        password.type = showing ? 'text' : 'password';
        reveal.textContent = showing ? 'Hide' : 'Show';
        reveal.setAttribute('aria-label', showing ? 'Hide password' : 'Show password');
        reveal.setAttribute('aria-pressed', String(showing));
        password.focus();
    });

    password.focus();
}

if (window.location.pathname.endsWith('/lock.html')) {
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => {
            void initializeLockScreen();
        }, { once: true });
    } else {
        void initializeLockScreen();
    }
}
