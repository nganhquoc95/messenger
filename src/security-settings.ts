import { invoke } from '@tauri-apps/api/core';

interface LockStatus {
    enabled: boolean;
    locked: boolean;
    hasPassword: boolean;
    timeoutSeconds: number;
    lockOnStartup: boolean;
    lockOnFocusLoss: boolean;
}

function setMessage(message: string, isError = true): void {
    const element = document.querySelector<HTMLElement>('#statusMessage');
    if (!element) return;
    element.textContent = message;
    element.style.color = isError ? '#ff8c91' : '#8de0b1';
}

function field<T extends HTMLElement>(selector: string): T | null {
    return document.querySelector<T>(selector);
}

async function initializeSecuritySettings(): Promise<void> {
    const enabled = field<HTMLInputElement>('#enabled');
    const password = field<HTMLInputElement>('#newPassword');
    const confirmPassword = field<HTMLInputElement>('#confirmPassword');
    const passwordHint = field<HTMLElement>('#passwordHint');
    const timeout = field<HTMLSelectElement>('#timeout');
    const lockOnStartup = field<HTMLInputElement>('#lockOnStartup');
    const lockOnFocusLoss = field<HTMLInputElement>('#lockOnFocusLoss');
    const save = field<HTMLButtonElement>('#saveSettings');
    const lockNow = field<HTMLButtonElement>('#lockNow');
    const back = field<HTMLButtonElement>('#backToMessenger');
    const reveal = field<HTMLButtonElement>('#revealNewPassword');
    if (!enabled || !password || !confirmPassword || !passwordHint || !timeout
        || !lockOnStartup || !lockOnFocusLoss
        || !save || !lockNow || !back || !reveal) return;

    let currentStatus: LockStatus;
    try {
        currentStatus = await invoke<LockStatus>('get_lock_state');
        if (currentStatus.locked) {
            setMessage('Unlock Messenger before changing security settings.');
            save.disabled = true;
            lockNow.disabled = true;
            return;
        }
    } catch (error) {
        setMessage(`Could not load security settings: ${String(error)}`);
        save.disabled = true;
        lockNow.disabled = true;
        return;
    }

    enabled.checked = currentStatus.enabled;
    timeout.value = String(currentStatus.timeoutSeconds);
    lockOnStartup.checked = currentStatus.lockOnStartup;
    lockOnFocusLoss.checked = currentStatus.lockOnFocusLoss;
    lockNow.disabled = !currentStatus.enabled;
    passwordHint.textContent = currentStatus.hasPassword
        ? 'Use at least 4 characters. Leave both fields blank to keep the current PIN.'
        : 'Set a PIN or password with at least 4 characters before enabling the lock.';

    reveal.addEventListener('click', () => {
        const showing = password.type === 'password';
        password.type = showing ? 'text' : 'password';
        confirmPassword.type = showing ? 'text' : 'password';
        reveal.textContent = showing ? 'Hide' : 'Show';
        reveal.setAttribute('aria-label', showing ? 'Hide password' : 'Show password');
        reveal.setAttribute('aria-pressed', String(showing));
        password.focus();
    });

    save.addEventListener('click', async () => {
        setMessage('');
        if (password.value !== confirmPassword.value) {
            setMessage('The PIN or password entries do not match.');
            return;
        }
        save.disabled = true;
        try {
            currentStatus = await invoke<LockStatus>('configure_application_lock', {
                password: password.value || null,
                enabled: enabled.checked,
                timeoutSeconds: Number(timeout.value),
                lockOnStartup: lockOnStartup.checked,
                lockOnFocusLoss: lockOnFocusLoss.checked,
            });
            password.value = '';
            confirmPassword.value = '';
            lockNow.disabled = !currentStatus.enabled;
            passwordHint.textContent = currentStatus.hasPassword
                ? 'Use at least 4 characters. Leave both fields blank to keep the current PIN.'
                : 'Set a PIN or password with at least 4 characters before enabling the lock.';
            setMessage('Security settings saved.', false);
        } catch (error) {
            setMessage(String(error));
        } finally {
            save.disabled = false;
        }
    });

    lockNow.addEventListener('click', async () => {
        setMessage('');
        lockNow.disabled = true;
        try {
            await invoke('lock_application_now');
        } catch (error) {
            setMessage(String(error));
            lockNow.disabled = false;
        }
    });

    back.addEventListener('click', async () => {
        back.disabled = true;
        try {
            await invoke('return_to_messenger');
        } catch (error) {
            setMessage(String(error));
            back.disabled = false;
        }
    });

    let lastActivityUpdate = 0;
    const recordActivity = () => {
        const now = Date.now();
        if (now - lastActivityUpdate < 2000) return;
        lastActivityUpdate = now;
        void invoke('record_lock_activity').catch((error: unknown) => {
            console.error('Could not update application lock activity:', error);
        });
    };
    for (const eventName of ['pointerdown', 'keydown', 'wheel', 'touchstart', 'input']) {
        window.addEventListener(eventName, recordActivity, { capture: true, passive: true });
    }
}

if (window.location.pathname.endsWith('/security.html')) {
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => {
            void initializeSecuritySettings();
        }, { once: true });
    } else {
        void initializeSecuritySettings();
    }
}
