const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('messengerPermissions', {
    reportMediaError: (error) => {
        ipcRenderer.send('media-access-error', {
            name: typeof error.name === 'string' ? error.name : '',
            message: typeof error.message === 'string' ? error.message : '',
            mediaTypes: Array.isArray(error.mediaTypes)
                ? error.mediaTypes.filter((type) => type === 'audio' || type === 'video')
                : []
        });
    }
});
