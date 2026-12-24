(function () {
    if (window.__messengerInitInstalled) {
        return;
    }
    window.__messengerInitInstalled = true;

    var invoke = function (command, args) {
        try {
            if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) {
                return window.__TAURI_INTERNALS__.invoke(command, args || {});
            }
            if (window.__TAURI__ && window.__TAURI__.ipc && window.__TAURI__.ipc.invoke) {
                return window.__TAURI__.ipc.invoke(command, args || {});
            }
        } catch (error) {
            console.error('Failed to invoke Tauri command', command, error);
        }
        return Promise.resolve();
    };

    // Exposed to the page for the getUserMedia error reporter below.
    window.messengerPermissions = {
        reportMediaError: function (error) {
            invoke('report_media_error', {
                name: typeof error.name === 'string' ? error.name : '',
                message: typeof error.message === 'string' ? error.message : '',
                mediaTypes: Array.isArray(error.mediaTypes)
                    ? error.mediaTypes.filter(function (type) {
                        return type === 'audio' || type === 'video';
                    })
                    : []
            });
        }
    };

    // Report getUserMedia failures so the main process can show actionable
    // guidance instead of failing silently.
    (function installMediaErrorReporter() {
        function install() {
            if (
                !navigator.mediaDevices ||
                typeof navigator.mediaDevices.getUserMedia !== 'function' ||
                navigator.mediaDevices.__messengerErrorReporterInstalled
            ) {
                return false;
            }

            var originalGetUserMedia = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
            navigator.mediaDevices.getUserMedia = async function (constraints) {
                try {
                    return await originalGetUserMedia(constraints);
                } catch (error) {
                    var handledErrors = [
                        'NotAllowedError',
                        'NotFoundError',
                        'NotReadableError',
                        'SecurityError'
                    ];
                    if (handledErrors.includes(error && error.name)) {
                        var mediaTypes = [];
                        if (constraints.audio) mediaTypes.push('audio');
                        if (constraints.video) mediaTypes.push('video');
                        if (window.messengerPermissions) {
                            window.messengerPermissions.reportMediaError({
                                name: error.name,
                                message: error.message,
                                mediaTypes: mediaTypes
                            });
                        } else {
                            invoke('report_media_error', {
                                name: error.name,
                                message: error.message,
                                mediaTypes: mediaTypes
                            });
                        }
                    }
                    throw error;
                }
            };
            Object.defineProperty(navigator.mediaDevices, '__messengerErrorReporterInstalled', {
                value: true
            });
            return true;
        }

        if (!install()) {
            document.addEventListener('DOMContentLoaded', install, { once: true });
            window.addEventListener('load', install, { once: true });
        }
    })();

    // Unread badge count. Pushed to Rust whenever the title or chat list changes.
    function getUnreadMessageCounter() {
        var unreadMessageCounter = 0;

        var ariaLabelMatches = document.querySelector(
            '[aria-label*="unread message"], [aria-label*="unread Message"]'
        );
        if (ariaLabelMatches) {
            var match = ariaLabelMatches.getAttribute('aria-label').match(/(\d+)/);
            if (match) {
                return parseInt(match[1], 10);
            }
        }

        try {
            var accountControlsAndSettings = document.querySelectorAll('div[role="navigation"]')[1];
            if (accountControlsAndSettings) {
                var messagesItem = accountControlsAndSettings.childNodes[1];
                if (messagesItem) {
                    var messengerCounterEle = messagesItem.querySelector(
                        'div[role=button] span span, a span span:not(:empty)'
                    );
                    if (messengerCounterEle && messengerCounterEle.innerText) {
                        unreadMessageCounter = parseInt(messengerCounterEle.innerText, 10) || 0;
                    }
                }
            }
        } catch (error) {
            console.error('Error getting unread count:', error);
        }

        if (unreadMessageCounter === 0 && document.title) {
            var titleMatch = document.title.match(/^\((\d+)\)/);
            if (titleMatch) {
                unreadMessageCounter = parseInt(titleMatch[1], 10) || 0;
            }
        }

        return unreadMessageCounter;
    }

    var lastPublishedCount = -1;
    function publishUnreadCount() {
        try {
            var count = getUnreadMessageCounter();
            if (count !== lastPublishedCount) {
                lastPublishedCount = count;
                invoke('set_unread_count', { count });
            }
        } catch (error) {
            console.error('Failed to read unread count:', error);
        }
    }

    function injectStyles() {
        if (document.getElementById('messenger-custom-styles')) {
            return;
        }
        var style = document.createElement('style');
        style.id = 'messenger-custom-styles';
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
                min-height: 100%!important;
            }

            div[data-pagelet="MWInboxDetail"] > div[role="region"],
            div[data-pagelet="MWInboxDetail"] > div[role="region"] > div > div > div {
                max-height: 100vh !important;
            }

            div[data-pagelet="MWInboxDetail"] > div[role="region"] > div > div > div > div {
                max-height: calc(100vh - 2 * var(--messenger-card-spacing)) !important;
            }

            div[role="banner"] + div > div > div > div {
                margin-bottom: 0!important;
            }

            div[role="banner"] + div > div > div > div > div > div {
                max-height: 100vh!important;
            }

            div[data-pagelet="MWInboxDetail"] > [role="main"] {
                max-height: 100vh!important;
            }

            div[data-pagelet="MWInboxDetail"] > [role="main"] > div > div > div {
                max-height: 100vh!important;
            }

            div[data-pagelet="MWInboxDetail"] > [role="main"] > div > div > div > div {
                max-height: calc(100vh - 2*var(--messenger-card-spacing))!important;
            }

            [data-comp-id="22222"] { display: none !important; }
            [role="tablist"] {
                height: 50px !important;
                position: fixed !important;
                bottom: 0 !important;
                z-index: 1 !important;
            }
            [role="tablist"] > [data-type="container"]:nth-last-child(1 of :not([role="tab"])) {
                position: fixed;
                top: 0;
            }
            * {
                -webkit-user-select: text !important;
                user-select: text !important;
                -webkit-touch-callout: default !important;
            }
            html, body {
                -webkit-user-select: text !important;
                user-select: text !important;
            }
        `;
        (document.head || document.documentElement).appendChild(style);
    }

    // Override chat title clicks so they open conversation info instead of
    // navigating to the profile.
    function overrideChatTitleClick() {
        if (window.__chatTitleOverrideInjected) {
            return;
        }
        window.__chatTitleOverrideInjected = true;

        var headerSelector = '[data-pagelet="MWInboxDetail_MessageList_Header"]';

        function findTitleLink(container) {
            return container.querySelector('[role="link"]') || container.querySelector('a');
        }

        function findConversationInfoButton(container) {
            var buttons = container.querySelectorAll('[role="button"]');

            for (var i = 0; i < buttons.length; i++) {
                var button = buttons[i];
                var label = (button.getAttribute('aria-label') || '').toLowerCase();
                var title = (button.getAttribute('title') || '').toLowerCase();

                if (label.includes('info') || label.includes('details') || title.includes('info') || title.includes('details')) {
                    return button;
                }
            }

            return container.querySelector('.x1c9tyrk[role="button"]') || buttons[0] || null;
        }

        function handleTitleClick(event) {
            var target = event.target && typeof event.target.closest === 'function'
                ? event.target.closest('[role="link"], a')
                : null;
            if (!target) {
                return;
            }

            var header = target.closest(headerSelector);
            if (!header) {
                return;
            }

            var titleLink = findTitleLink(header);
            if (!titleLink || (target !== titleLink && !titleLink.contains(target))) {
                return;
            }

            var conversationInfoEl = findConversationInfoButton(header);
            if (!conversationInfoEl || typeof conversationInfoEl.click !== 'function') {
                return;
            }

            event.preventDefault();
            event.stopPropagation();
            event.stopImmediatePropagation();
            conversationInfoEl.click();
        }

        document.addEventListener('mousedown', handleTitleClick, true);
        document.addEventListener('click', handleTitleClick, true);
    }

    function blobToBase64(blob) {
        return new Promise(function (resolve, reject) {
            var reader = new FileReader();
            reader.onloadend = function () {
                resolve(String(reader.result).split(',')[1]);
            };
            reader.onerror = reject;
            reader.readAsDataURL(blob);
        });
    }

    function handleContextMenu(event) {
        event.preventDefault();

        var x = event.clientX;
        var y = event.clientY;
        var element = document.elementFromPoint(x, y);
        var postText = getPostText(element);
        if (postText) {
            copyText(postText);
        }
        var image = element && element.closest ? element.closest('img') : null;
        var srcURL = image ? (image.currentSrc || image.src) : '';
        var hasImageContents = !!image && !!(image.currentSrc || image.src);
        var imageData = null;

        if (hasImageContents && (srcURL.startsWith('blob:') || srcURL.startsWith('data:'))) {
            fetch(srcURL)
                .then(function (response) { return response.blob(); })
                .then(blobToBase64)
                .then(function (data) { imageData = data; })
                .catch(function () {})
                .then(function () {
                    invoke('show_context_menu', {
                        x: x,
                        y: y,
                        selectionText: window.getSelection() ? window.getSelection().toString() : '',
                        isEditable: !!(
                            (element && element.isContentEditable) ||
                            (element && /^(INPUT|TEXTAREA|SELECT)$/.test(element.tagName))
                        ),
                        hasImageContents: hasImageContents,
                        srcURL: srcURL || null,
                        imageData: imageData
                    });
                });
            return;
        }

        invoke('show_context_menu', {
            x: x,
            y: y,
            selectionText: window.getSelection() ? window.getSelection().toString() : '',
            isEditable: !!(
                (element && element.isContentEditable) ||
                (element && /^(INPUT|TEXTAREA|SELECT)$/.test(element.tagName))
            ),
            hasImageContents: hasImageContents,
            srcURL: srcURL || null,
            imageData: imageData
        });
    }


    function hideOpenAppButtons() {
        document.querySelectorAll('.fixed-container.bottom').forEach(function (element) {
            try {
                var text = (element.innerText || element.textContent || '').toLowerCase();
                if (text.indexOf('open app') !== -1) {
                    element.style.display = 'none';
                    element.setAttribute('aria-hidden', 'true');
                }
            } catch (error) {
                // Ignore elements that cannot be inspected.
            }
        });
    }

    function replaceMessengerToProfile() {
        if (window.__messengerProfileTabInjected) {
            return;
        }
        window.__messengerProfileTabInjected = true;

        function updateMessengerTabToProfile() {
            try {
                var tabList = document.querySelector('[role="tablist"]');
                if (!tabList) return;

                var profileTab = tabList.querySelector('[role="tab"][aria-label*="messages"]');
                if (!profileTab) return;

                var aria = profileTab.getAttribute('aria-label') || '';
                profileTab.setAttribute('aria-label', aria.replace(/messages/gi, 'profile'));
                profileTab.setAttribute('data-action-id', '32742');

                if (!profileTab.dataset._profileHandlerAttached) {
                    profileTab.dataset._profileHandlerAttached = '1';

                    var performSequentialActions = function () {
                        try {
                            var first = document.querySelector('[data-action-id="32742"]');
                            if (first) first.click();
                        } catch (error) {}

                        setTimeout(function () {
                            try {
                                var second = document.querySelector('[data-action-id="32757"]');
                                if (second) second.click();
                            } catch (error) {}
                        }, 250);
                    };

                    profileTab.addEventListener('click', function (event) {
                        event.preventDefault();
                        event.stopPropagation();
                        performSequentialActions();
                    }, { capture: true });

                    profileTab.addEventListener('keydown', function (event) {
                        if (event.key === 'Enter' || event.key === ' ') {
                            event.preventDefault();
                            event.stopPropagation();
                            performSequentialActions();
                        }
                    }, { capture: true });
                }

                var iconSpan = profileTab.querySelector('.native-text span, span.f3, .native-text');
                if (iconSpan) {
                    if (iconSpan.tagName.toLowerCase() === 'span') {
                        iconSpan.textContent = '👤';
                    } else {
                        iconSpan.innerText = '👤';
                    }
                }
            } catch (error) {
                // Ignore transient DOM mutations.
            }
        }

        updateMessengerTabToProfile();

        try {
            new MutationObserver(updateMessengerTabToProfile).observe(document.documentElement || document.body, {
                childList: true,
                subtree: true
            });
        } catch (error) {
            // Ignore environments without MutationObserver.
        }
    }

    function preventOpenPost() {
        if (window.__messengerPreventClickInjected) {
            return;
        }
        window.__messengerPreventClickInjected = true;

        var mouseDownPos = null;
        var suppressClickAfterSelection = false;

        document.addEventListener('mousedown', function (event) {
            mouseDownPos = { x: event.clientX, y: event.clientY };
            suppressClickAfterSelection = false;
        }, true);

        document.addEventListener('mouseup', function (event) {
            try {
                var selection = window.getSelection ? window.getSelection() : null;
                var text = selection ? (selection.toString ? selection.toString() : '') : '';
                var moved = false;
                if (mouseDownPos) {
                    moved = Math.abs(event.clientX - mouseDownPos.x) > 3 ||
                        Math.abs(event.clientY - mouseDownPos.y) > 3;
                }
                if ((text && text.trim().length > 0) || moved) {
                    suppressClickAfterSelection = true;
                    setTimeout(function () {
                        suppressClickAfterSelection = false;
                    }, 350);
                }
            } catch (error) {
                // Ignore selection APIs that are unavailable.
            }
        }, true);

        document.addEventListener('click', function (event) {
            try {
                if (suppressClickAfterSelection) {
                    event.preventDefault();
                    event.stopPropagation();
                    suppressClickAfterSelection = false;
                }
            } catch (error) {
                // Ignore events that cannot be cancelled.
            }
        }, true);
    }

    function getPostText(element) {
        var selectors = [
            '[role="article"]',
            'article',
            '[data-pagelet^="FeedUnit_"]',
            '[data-testid="post_message"]',
            '.story_body_container',
            'div[data-ft]'
        ];

        var post = null;
        var current = element;
        while (current && current !== document.body) {
            for (var i = 0; i < selectors.length; i++) {
                try {
                    if (current.matches && current.matches(selectors[i])) {
                        post = current;
                        break;
                    }
                } catch (error) {
                    // Ignore invalid selectors.
                }
            }
            if (post) break;
            current = current.parentElement;
        }

        if (!post) {
            current = element;
            while (current && current !== document.body) {
                if ((current.innerText || '').trim().length > 20) {
                    post = current;
                    break;
                }
                current = current.parentElement;
            }
        }

        return post ? ((post.innerText || '').trim()) : '';
    }

    function fallbackCopyText(text) {
        var textarea = document.createElement('textarea');
        textarea.value = text;
        textarea.style.position = 'fixed';
        textarea.style.opacity = '0';
        document.body.appendChild(textarea);
        textarea.select();
        try {
            document.execCommand('copy');
        } catch (error) {
            // Ignore clipboard failures.
        }
        document.body.removeChild(textarea);
    }

    function copyText(text) {
        if (!text || !text.trim()) return;
        if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(text).catch(function () {
                fallbackCopyText(text);
            });
        } else {
            fallbackCopyText(text);
        }
    }

    function install() {
        injectStyles();
        overrideChatTitleClick();
        hideOpenAppButtons();
        replaceMessengerToProfile();
        preventOpenPost();

        if (!window.__messengerContextMenuInstalled) {
            window.__messengerContextMenuInstalled = true;
            document.addEventListener('contextmenu', handleContextMenu, true);
        }
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', install, { once: true });
    } else {
        install();
    }

    document.addEventListener('DOMContentLoaded', publishUnreadCount, { once: true });
    window.addEventListener('load', publishUnreadCount, { once: true });

    // The title element is a cheap, reliable signal for Messenger's badge.
    try {
        new MutationObserver(function () {
            publishUnreadCount();
            hideOpenAppButtons();
        }).observe(document.documentElement || document.body, {
            childList: true,
            subtree: true,
            characterData: true
        });
    } catch (error) {
        // Ignore observers that are unavailable.
    }

    window.setInterval(publishUnreadCount, 1000);
})();