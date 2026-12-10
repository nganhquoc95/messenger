const TRUSTED_HOSTNAMES = new Set(['messenger.com', 'facebook.com']);

const isTrustedAppOrigin = (url) => {
    try {
        const parsedUrl = new URL(url);
        const hostname = parsedUrl.hostname.toLowerCase();
        const isAllowedHost = [...TRUSTED_HOSTNAMES].some((trustedHostname) =>
            hostname === trustedHostname || hostname.endsWith(`.${trustedHostname}`)
        );

        return parsedUrl.protocol === 'https:' && isAllowedHost;
    } catch {
        return false;
    }
};

const normalizeMediaTypes = (mediaTypes) => [...new Set(
    (Array.isArray(mediaTypes) ? mediaTypes : [])
        .filter((mediaType) => mediaType === 'audio' || mediaType === 'video')
)];

const getRequestedMediaTypes = (permission, details = {}) => {
    if (permission !== 'media') {
        return [];
    }

    const fromRequest = normalizeMediaTypes(details.mediaTypes);
    if (fromRequest.length > 0) {
        return fromRequest;
    }

    return normalizeMediaTypes(
        details.mediaType === 'audio' || details.mediaType === 'video'
            ? [details.mediaType]
            : []
    );
};

const isTrustedRequest = (details = {}, fallbackOrigin = '') => {
    const securityOrigin = details.securityOrigin;
    const requestingUrl = details.requestingUrl;
    const candidateOrigins = [securityOrigin, requestingUrl, fallbackOrigin]
        .filter(Boolean);

    return candidateOrigins.length > 0
        && candidateOrigins.every(isTrustedAppOrigin);
};

const isBlockedStatus = (platform, status) =>
    status === 'denied'
    || status === 'restricted'
    || (platform === 'darwin' && status === 'unknown');

const createMediaPermissionManager = ({
    platform,
    systemPreferences,
    showGuidance,
    logger = console
}) => {
    const pendingRequests = new Map();
    const requestedMediaTypes = new Set();

    const getStatus = (mediaType) => {
        const deviceType = mediaType === 'audio' ? 'microphone' : 'camera';
        return systemPreferences.getMediaAccessStatus(deviceType);
    };

    const ensureMediaAccess = async (mediaType) => {
        const status = getStatus(mediaType);
        if (status === 'granted') {
            return true;
        }

        if (isBlockedStatus(platform, status)) {
            await showGuidance({
                reason: 'os-denied',
                mediaTypes: [mediaType],
                status
            });
            return false;
        }

        if (platform !== 'darwin') {
            return true;
        }

        const deviceType = mediaType === 'audio' ? 'microphone' : 'camera';
        if (
            status !== 'not-determined'
            || (requestedMediaTypes.has(mediaType) && !pendingRequests.has(deviceType))
        ) {
            await showGuidance({
                reason: 'os-unavailable',
                mediaTypes: [mediaType],
                status
            });
            return false;
        }

        requestedMediaTypes.add(mediaType);

        if (!pendingRequests.has(deviceType)) {
            pendingRequests.set(
                deviceType,
                systemPreferences.askForMediaAccess(deviceType)
            );
        }

        try {
            const granted = await pendingRequests.get(deviceType);
            if (!granted) {
                await showGuidance({
                    reason: 'os-denied',
                    mediaTypes: [mediaType],
                    status: getStatus(mediaType)
                });
            }
            return granted;
        } finally {
            pendingRequests.delete(deviceType);
        }
    };

    const canCheckMedia = (permission, requestingOrigin, details = {}) => {
        const mediaTypes = getRequestedMediaTypes(permission, details);

        if (
            mediaTypes.length === 0
            || !isTrustedRequest(details, requestingOrigin)
        ) {
            return false;
        }

        try {
            return mediaTypes.every((mediaType) =>
                !isBlockedStatus(platform, getStatus(mediaType))
            );
        } catch (error) {
            logger.error('Failed to check operating system media access:', error);
            return false;
        }
    };

    const requestMedia = async (permission, details = {}) => {
        const mediaTypes = getRequestedMediaTypes(permission, details);

        if (mediaTypes.length === 0 || !isTrustedRequest(details)) {
            return false;
        }

        try {
            for (const mediaType of mediaTypes) {
                if (!await ensureMediaAccess(mediaType)) {
                    return false;
                }
            }
            return true;
        } catch (error) {
            logger.error('Failed to request operating system media access:', error);
            await showGuidance({
                reason: 'status-error',
                mediaTypes
            });
            return false;
        }
    };

    const registerSession = (targetSession) => {
        targetSession.setPermissionRequestHandler(
            (webContents, permission, callback, details) => {
                const pageOrigin = webContents && typeof webContents.getURL === 'function'
                    ? webContents.getURL()
                    : '';
                const requestDetails = {
                    ...details,
                    requestingUrl: details.requestingUrl || pageOrigin
                };

                requestMedia(permission, requestDetails).then(callback, (error) => {
                    logger.error('Unexpected media permission request failure:', error);
                    callback(false);
                });
            }
        );

        targetSession.setPermissionCheckHandler(
            (webContents, permission, requestingOrigin, details) =>
                canCheckMedia(permission, requestingOrigin, details)
        );
    };

    return {
        canCheckMedia,
        registerSession,
        requestMedia
    };
};

module.exports = {
    createMediaPermissionManager,
    getRequestedMediaTypes,
    isBlockedStatus,
    isTrustedAppOrigin
};
