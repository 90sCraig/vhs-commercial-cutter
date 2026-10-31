const { contextBridge, ipcRenderer, webUtils } = require('electron');

contextBridge.exposeInMainWorld('api', {
  pathForFile: (file) => {
    try { return webUtils.getPathForFile(file); } catch (_) { return file.path || null; }
  },
  ffmpegPaths: () => ipcRenderer.invoke('ffmpeg:paths'),
  appVersion: () => ipcRenderer.invoke('app:version'),
  playbackCapabilities: () => ipcRenderer.invoke('playback:capabilities'),
  playbackSurface: bounds => ipcRenderer.send('playback:surface', bounds),
  playbackOpen: (source, id) => ipcRenderer.invoke('playback:open', { source, id }),
  playbackAction: (id, action, value) => ipcRenderer.invoke('playback:action', { id, action, value }),
  onPlaybackState: cb => ipcRenderer.on('playback:state', (_e, data) => cb(data)),
  openVideo: () => ipcRenderer.invoke('dialog:openVideo'),
  openFolder: () => ipcRenderer.invoke('dialog:openFolder'),
  loadSession: (source) => ipcRenderer.invoke('session:load', source),
  saveSession: (source, session) => ipcRenderer.sendSync('session:save', { source, session }),
  confirmReplaceCuts: () => ipcRenderer.invoke('dialog:replaceCuts'),
  probe: (filePath) => ipcRenderer.invoke('video:probe', filePath),
  detect: (filePath, opts) => ipcRenderer.invoke('detect:run', { filePath, opts }),
  detectSample: (filePath, opts, range) => ipcRenderer.invoke('detect:sample', { filePath, opts, range }),
  calibrate: (filePath, opts) => ipcRenderer.invoke('detect:calibrate', { filePath, opts }),
  scanTears: (filePath) => ipcRenderer.invoke('tears:scan', { filePath }),
  export: (payload) => ipcRenderer.invoke('export:run', payload),
  abortJob: () => ipcRenderer.invoke('job:abort'),
  saveCutPoints: (payload) => ipcRenderer.invoke('cutpoints:save', payload),
  renderPreview: (payload) => ipcRenderer.invoke('preview:render', payload),
  buildProxy: (filePath, duration) => ipcRenderer.invoke('proxy:ensure', { filePath, duration }),
  getSettings: () => ipcRenderer.invoke('settings:get'),
  // Synchronous on purpose. index.html resolves the theme in a head script to
  // set the palette before the first paint, and an async round-trip would show
  // a frame of the wrong one on every launch. These cannot call src/theme.js
  // directly: preload runs sandboxed, where require is limited to electron and
  // a few built-ins, so the resolver stays in the main process.
  settingsSync: () => ipcRenderer.sendSync('settings:getSync'),
  themes: () => ipcRenderer.sendSync('theme:listSync'),
  resolveTheme: (settings, systemPrefersDark) =>
    ipcRenderer.sendSync('theme:resolveSync', { settings, systemPrefersDark }),
  setSettings: (partial) => ipcRenderer.invoke('settings:set', partial),
  cacheSize: () => ipcRenderer.invoke('proxy:cacheSize'),
  clearCache: () => ipcRenderer.invoke('proxy:clearCache'),
  testEncoder: (encoder) => ipcRenderer.invoke('encoder:test', encoder),
  onEncoderDetected: (cb) => ipcRenderer.on('encoder:detected', (_e, enc) => cb(enc)),
  checkForUpdates: () => ipcRenderer.invoke('update:check'),
  downloadUpdate: () => ipcRenderer.invoke('update:download'),
  installUpdate: () => ipcRenderer.invoke('update:install'),
  onUpdateAvailable: (cb) => ipcRenderer.on('update:available', (_e, d) => cb(d)),
  onUpdateProgress: (cb) => ipcRenderer.on('update:progress', (_e, p) => cb(p)),
  onUpdateDownloaded: (cb) => ipcRenderer.on('update:downloaded', (_e, d) => cb(d)),
  onUpdateError: (cb) => ipcRenderer.on('update:error', (_e, m) => cb(m)),
  showItem: (p) => ipcRenderer.invoke('shell:showItem', p),

  onDetectProgress: (cb) => ipcRenderer.on('detect:progress', (_e, p) => cb(p)),
  onExportProgress: (cb) => ipcRenderer.on('export:progress', (_e, p) => cb(p)),
  onExportStatus: (cb) => ipcRenderer.on('export:status', (_e, s) => cb(s)),
  onProxyProgress: (cb) => ipcRenderer.on('proxy:progress', (_e, p) => cb(p)),
});
