const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('review', {
  open: () => ipcRenderer.invoke('prototype:open'),
  initial: () => ipcRenderer.invoke('prototype:initial'),
  action: (name, value) => ipcRenderer.invoke('prototype:action', name, value),
  onState: cb => ipcRenderer.on('prototype:state', (_e, state) => cb(state)),
});
