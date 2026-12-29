interface Window {
    __messengerDesktopEnhancementsInstalled?: boolean;
}

(() => {
    const installMessengerEnhancements = () => {
        if (window.__messengerDesktopEnhancementsInstalled) return;
        window.__messengerDesktopEnhancementsInstalled = true;

        const style = document.createElement('style');
        style.textContent = `
            ::-webkit-scrollbar { display: none; }
            body::-webkit-scrollbar {
                overflow: auto;
                -ms-overflow-style: none;
                scrollbar-width: none;
            }
            div[role="banner"] { display: none !important; }
            div[role="banner"] + div > div > div {
                top: 0 !important;
                min-height: 100% !important;
            }
            div[data-pagelet="MWInboxDetail"] > div[role="region"],
            div[data-pagelet="MWInboxDetail"] > div[role="region"] > div > div > div,
            div[data-pagelet="MWInboxDetail"] > [role="main"],
            div[data-pagelet="MWInboxDetail"] > [role="main"] > div > div > div {
                max-height: 100vh !important;
            }
            div[data-pagelet="MWInboxDetail"] > div[role="region"] > div > div > div > div,
            div[data-pagelet="MWInboxDetail"] > [role="main"] > div > div > div > div {
                max-height: calc(100vh - 2 * var(--messenger-card-spacing)) !important;
            }
            div[role="banner"] + div > div > div > div { margin-bottom: 0 !important; }
            div[role="banner"] + div > div > div > div > div > div {
                max-height: 100vh !important;
            }
        `;
        document.head.append(style);

        document.addEventListener('click', (event) => {
            const target = event.target instanceof Element
                ? event.target.closest('[role="link"], a')
                : null;
            const header = target?.closest('[data-pagelet="MWInboxDetail_MessageList_Header"]');
            if (!header) return;

            const titleLink = header.querySelector('[role="link"], a');
            if (!titleLink || (target !== titleLink && !titleLink.contains(target))) return;

            const buttons = [...header.querySelectorAll<HTMLElement>('[role="button"]')];
            const infoButton = buttons.find((button) => {
                const label = `${button.getAttribute('aria-label') || ''} ${button.title || ''}`
                    .toLowerCase();
                return label.includes('info') || label.includes('details');
            }) || header.querySelector<HTMLElement>('.x1c9tyrk[role="button"]') || buttons[0];

            if (infoButton) {
                event.preventDefault();
                event.stopImmediatePropagation();
                infoButton.click();
            }
        }, true);

        document.addEventListener('keydown', (event) => {
            if (!event.ctrlKey || !/^[1-9]$/.test(event.key)) return;
            const index = Number(event.key) - 1;
            const selectors = [
                '[role="grid"] [role="row"]',
                '[data-testid="mwthreadlist-item"]',
                '.x1n2onr6[role="link"]'
            ];
            const items = selectors.map((selector) =>
                document.querySelectorAll<HTMLElement>(selector))
                .find((matches) => matches.length > 0);
            const item = items?.[index];
            if (item) {
                event.preventDefault();
                item.click();
            }
        }, true);
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', installMessengerEnhancements, { once: true });
    } else {
        installMessengerEnhancements();
    }
})();
