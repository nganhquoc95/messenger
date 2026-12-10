const test = require('node:test');
const assert = require('node:assert/strict');

const {
    createMediaPermissionManager,
    getRequestedMediaTypes,
    isBlockedStatus,
    isTrustedAppOrigin
} = require('../src/media-permissions');

const createManager = ({
    platform = 'darwin',
    statuses = {},
    askResults = {}
} = {}) => {
    const asked = [];
    const guidance = [];
    const systemPreferences = {
        getMediaAccessStatus: (deviceType) => statuses[deviceType] || 'granted',
        askForMediaAccess: async (deviceType) => {
            asked.push(deviceType);
            return askResults[deviceType] !== false;
        }
    };

    const manager = createMediaPermissionManager({
        platform,
        systemPreferences,
        showGuidance: async (details) => guidance.push(details)
    });

    return { asked, guidance, manager };
};

test('accepts only trusted HTTPS application origins', () => {
    assert.equal(isTrustedAppOrigin('https://www.messenger.com/messages'), true);
    assert.equal(isTrustedAppOrigin('https://facebook.com/messages'), true);
    assert.equal(isTrustedAppOrigin('http://messenger.com'), false);
    assert.equal(isTrustedAppOrigin('https://messenger.com.evil.test'), false);
    assert.equal(isTrustedAppOrigin('file:///messenger.com'), false);
});

test('extracts audio and video request types from Electron media details', () => {
    assert.deepEqual(
        getRequestedMediaTypes('media', { mediaTypes: ['audio', 'video', 'other'] }),
        ['audio', 'video']
    );
    assert.deepEqual(
        getRequestedMediaTypes('media', { mediaType: 'audio' }),
        ['audio']
    );
    assert.deepEqual(
        getRequestedMediaTypes('notifications', { mediaTypes: ['audio'] }),
        []
    );
});

test('denies media checks for untrusted and mismatched origins', () => {
    const { manager } = createManager();

    assert.equal(manager.canCheckMedia('media', 'https://evil.test', {
        mediaType: 'audio'
    }), false);
    assert.equal(manager.canCheckMedia('media', 'https://messenger.com', {
        mediaType: 'audio',
        securityOrigin: 'https://evil.test'
    }), false);
});

test('asks macOS once for each required device when status is not determined', async () => {
    const statuses = {
        microphone: 'not-determined',
        camera: 'not-determined'
    };
    const { asked, manager } = createManager({ statuses });

    assert.equal(await manager.requestMedia('media', {
        requestingUrl: 'https://www.messenger.com',
        mediaTypes: ['audio', 'video']
    }), true);
    assert.deepEqual(asked, ['microphone', 'camera']);

    statuses.microphone = 'denied';
    assert.equal(await manager.requestMedia('media', {
        requestingUrl: 'https://www.messenger.com',
        mediaTypes: ['audio']
    }), false);
    assert.deepEqual(asked, ['microphone', 'camera']);
});

test('audio requests do not require or request camera access', async () => {
    const { asked, manager } = createManager({
        statuses: {
            microphone: 'not-determined',
            camera: 'denied'
        }
    });

    assert.equal(await manager.requestMedia('media', {
        requestingUrl: 'https://messenger.com',
        mediaTypes: ['audio']
    }), true);
    assert.deepEqual(asked, ['microphone']);
});

test('reports denied Windows access without attempting an unsupported prompt', async () => {
    const { asked, guidance, manager } = createManager({
        platform: 'win32',
        statuses: {
            microphone: 'denied'
        }
    });

    assert.equal(await manager.requestMedia('media', {
        requestingUrl: 'https://messenger.com',
        mediaTypes: ['audio']
    }), false);
    assert.deepEqual(asked, []);
    assert.equal(guidance[0].reason, 'os-denied');
});

test('reuses an in-flight macOS prompt for concurrent requests', async () => {
    let resolvePrompt;
    const asked = [];
    const manager = createMediaPermissionManager({
        platform: 'darwin',
        systemPreferences: {
            getMediaAccessStatus: () => 'not-determined',
            askForMediaAccess: (deviceType) => {
                asked.push(deviceType);
                return new Promise((resolve) => {
                    resolvePrompt = resolve;
                });
            }
        },
        showGuidance: async () => {}
    });
    const details = {
        requestingUrl: 'https://messenger.com',
        mediaTypes: ['audio']
    };

    const firstRequest = manager.requestMedia('media', details);
    const secondRequest = manager.requestMedia('media', details);
    resolvePrompt(true);

    assert.deepEqual(await Promise.all([firstRequest, secondRequest]), [true, true]);
    assert.deepEqual(asked, ['microphone']);
});

test('identifies operating system statuses that must block access', () => {
    assert.equal(isBlockedStatus('win32', 'denied'), true);
    assert.equal(isBlockedStatus('win32', 'restricted'), true);
    assert.equal(isBlockedStatus('darwin', 'unknown'), true);
    assert.equal(isBlockedStatus('win32', 'unknown'), false);
});
