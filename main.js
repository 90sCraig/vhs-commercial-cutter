const { app, BrowserWindow, ipcMain, dialog, shell, powerSaveBlocker, nativeTheme } = require('electron');
const path = require('path');
const { ffprobeInfo, FFMPEG, FFPROBE, withJob, cancelJob } = require('./src/ffmpeg');
const { detect, detectSample, calibrate } = require('./src/detect');
const { exportVideo, renderPreview } = require('./src/export');
const os = require('os');
const { ensureProxy, proxyPathFor, cacheSize, clearCache } = require('./src/proxy');
const cutpoints = require('./src/cutpoints');
const { scanTears } = require('./src/tears');
const fs = require('fs');
const settings = require('./src/settings');
const theme = require('./src/theme');
const sessions = require('./src/sessions');
const updater = require('./src/updater');
const { spawn } = require('child_process');
const { PlaybackService, findMpv } = require('./src/playback/service');
const { MpvPlayback } = require('./src/playback/mpv');
const { VideoSurface } = require('./src/playback/surface');

let win;
const videoSurface = new VideoSurface(__dirname, process.resourcesPath, () => win);
const nativePlayback = new PlaybackService(findMpv(__dirname, process.resourcesPath), data => sendToWindow('playback:state', data), async binary => {
  let windowId = null;
  if (process.platform === 'win32' && !process.argv.includes('--mpv-window')) {
    try { windowId = await videoSurface.start(); }
    catch (e) { console.error('[video surface]', e.message); }
  }
  sendToWindow('playback:state', { type: 'surface-mode', embedded: !!windowId });
  return new MpvPlayback(binary, { windowId });
});
function closePlayback() { nativePlayback.close(); videoSurface.close(); }

function sendToWindow(channel, payload) {
  if (!win || win.isDestroyed() || win.webContents.isDestroyed()) return;
  win.webContents.send(channel, payload);
}

// Long ffmpeg runs are unattended by nature. If Windows sleeps mid-encode, an
// open GPU encoder session can wedge the driver on resume and take the desktop
// with it. This keeps the system awake; the display may still switch off.
async function keepAwake(fn) {
  const id = powerSaveBlocker.start('prevent-app-suspension');
  try {
    return await fn();
  } finally {
    try { powerSaveBlocker.stop(id); } catch (_) { /* already stopped */ }
  }
}

function createWindow() {
  win = new BrowserWindow({
    width: 1280,
    height: 820,
    minWidth: 900,
    minHeight: 640,
    // Wear the saved theme's page color from the first frame. Creating the
    // window dark and letting the stylesheet repaint it is a visible white-to-
    // dark or dark-to-white flash on every launch for anyone not on WCRG-TV.
    backgroundColor: theme.background(theme.resolve(settings.load(), nativeTheme.shouldUseDarkColors)),
    title: 'VHS Commercial Cutter',
    icon: path.join(__dirname, 'build', process.platform === 'win32' ? 'icon.ico' : 'icon.png'),
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });
  win.setMenuBarVisibility(false);
  win.on('closed', () => { cancelJob(); closePlayback(); });
  win.loadFile(path.join(__dirname, 'renderer', 'index.html'));
  win.webContents.once('did-finish-load', () => updater.initUpdater(win, settings.load().updateChannel));
  win.webContents.on('will-prevent-unload', (event) => {
    const choice = dialog.showMessageBoxSync(win, {
      type: 'warning', buttons: ['Stay', 'Close without saving'], defaultId: 0, cancelId: 0,
      message: 'The latest edits could not be saved.',
      detail: 'Stay to retry saving, or close and lose changes since the last successful save.',
    });
    if (choice === 1) event.preventDefault();
  });
}

// On first launch, find the fastest encoder that actually works on this
// machine rather than leaving everyone on CPU. Runs once: the result is
// written to settings, and the user can still change it by hand afterwards.
// Returns the encoder it settled on, or null if this is not the first run.
async function detectEncoderOnce() {
  const s = settings.load();
  if (s.encoderDetected) return null;
  for (const enc of ['nvenc', 'qsv', 'amf']) {
    const r = await probeEncoder(enc);
    if (r.ok) {
      settings.save({ encoder: enc, encoderDetected: true });
      return enc;
    }
  }
  settings.save({ encoder: 'cpu', encoderDetected: true });
  return 'cpu';
}

app.whenReady().then(() => {
  createWindow();
  // Probe after the window is up so startup stays instant. Exports read the
  // encoder from settings in this process, so the result takes effect as soon
  // as it lands; the message only refreshes the Settings dropdown.
  detectEncoderOnce()
    .then((enc) => {
      if (enc) sendToWindow('encoder:detected', enc);
    })
    .catch((e) => { console.error('[encoder] detection failed, keeping default:', e); });
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
  });
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
app.on('before-quit', () => { cancelJob(); closePlayback(); });

// --- IPC ---------------------------------------------------------------
ipcMain.handle('playback:capabilities', () => ({ mpv: !!nativePlayback.binary, requested: process.argv.includes('--mpv') }));
ipcMain.handle('playback:open', (_e, { source, id }) => nativePlayback.open(source, id));
ipcMain.handle('playback:action', (_e, { id, action, value }) => nativePlayback.action(id, action, value));
ipcMain.on('playback:surface', (event, bounds) => { if (win && event.sender === win.webContents) videoSurface.update(bounds); });
// A renderer reload must not leave an audible detached player behind.
app.on('web-contents-created', (_e, contents) => {
  contents.on('did-start-navigation', (_e, _url, _inPlace, mainFrame) => { if (mainFrame && win && contents === win.webContents) closePlayback(); });
});

function handleJob(channel, handler) {
  ipcMain.handle(channel, (...args) => withJob(() => handler(...args)));
}

ipcMain.handle('session:load', (_e, source) => sessions.load(path.join(app.getPath('userData'), 'sessions'), source));
// Synchronous acknowledgement keeps close/file-switch protection reliable:
// the renderer knows whether the small session document reached disk.
ipcMain.on('session:save', (event, { source, session }) => {
  try {
    sessions.save(path.join(app.getPath('userData'), 'sessions'), source, session);
    event.returnValue = { ok: true };
  } catch (e) { event.returnValue = { ok: false, error: e.message }; }
});
ipcMain.handle('dialog:replaceCuts', async () => {
  const result = await dialog.showMessageBox(win, {
    type: 'question', buttons: ['Keep current edits', 'Run detection'], defaultId: 0, cancelId: 0,
    message: 'Replace the current cuts with new detection results?',
    detail: 'You can restore the current cuts with Undo after detection finishes.',
  });
  return result.response === 1;
});

ipcMain.handle('ffmpeg:paths', () => ({ ffmpeg: FFMPEG, ffprobe: FFPROBE }));
ipcMain.handle('app:version', () => app.getVersion());

ipcMain.handle('dialog:openVideo', async () => {
  const res = await dialog.showOpenDialog(win, {
    title: 'Open video file',
    properties: ['openFile'],
    filters: [
      { name: 'Video', extensions: ['mp4', 'mkv', 'avi', 'mov', 'm2ts', 'ts', 'wmv', 'mpg', 'mpeg'] },
      { name: 'All files', extensions: ['*'] },
    ],
  });
  if (res.canceled || !res.filePaths.length) return null;
  return res.filePaths[0];
});

ipcMain.handle('dialog:openFolder', async () => {
  const res = await dialog.showOpenDialog(win, {
    title: 'Choose export folder',
    properties: ['openDirectory', 'createDirectory'],
  });
  if (res.canceled || !res.filePaths.length) return null;
  return res.filePaths[0];
});

ipcMain.handle('video:probe', async (_e, filePath) => {
  return ffprobeInfo(filePath);
});

// Black frames and silence read the same at 480p, and the proxy is local
// rather than across whatever drive the capture lives on. Falls back to the
// original whenever a proxy isn't sitting ready. Export never uses this.
function scanPathFor(filePath) {
  if (settings.load().detectOnProxy === false) return filePath;
  try {
    const p = proxyPathFor(filePath);
    if (fs.existsSync(p) && fs.statSync(p).size > 0) return p;
  } catch (_) { /* no proxy — scan the original */ }
  return filePath;
}

// Detection decodes on the CPU, deliberately. It is a decode-only pass feeding
// CPU filters (blackdetect, silencedetect) with no encoder on the other
// end, so hardware decode buys nothing and still pays to copy every frame back
// to system memory. Measured on a 480p proxy: 1.1s on the CPU against 4.2s with
// -hwaccel cuda, and the penalty scales with length rather than being a fixed
// startup cost (3.1s over 180s, 12.4s over 720s), so it is slower per frame and
// not just slower to start.
//
// scanEvents() still honours opts.hwaccel if it is set, so re-enabling this is
// one line — worth revisiting on a machine with a weak CPU.
handleJob('detect:run', async (_e, { filePath, opts }) => {
  return keepAwake(() => detect(scanPathFor(filePath), opts, {
    onProgress: (p) => sendToWindow('detect:progress', p),
  }));
});

// Runs on the proxy, which is local and small — a few seconds of decode. Never
// throws into the renderer: a failed tear scan should cost a notice, not an
// import, so it reports "inconclusive" and stays quiet.
handleJob('tears:scan', async (_e, { filePath }) => {
  try {
    const scanPath = scanPathFor(filePath);
    const info = await ffprobeInfo(scanPath);
    return await scanTears(scanPath, info.duration, info.fps);
  } catch (_) {
    return { tornPerSecond: 0, torn: 0, frames: 0, inconclusive: true };
  }
});

handleJob('detect:sample', async (_e, { filePath, opts, range }) => {
  return detectSample(scanPathFor(filePath), opts, range);
});

handleJob('detect:calibrate', async (_e, { filePath, opts }) => {
  return keepAwake(() => calibrate(scanPathFor(filePath), opts, {
    onProgress: (p) => sendToWindow('detect:progress', p),
    onStatus: (s) => sendToWindow('export:status', s),
  }));
});

let previewSeq = 0;
handleJob('preview:render', async (_e, payload) => {
  payload.encoder = settings.load().encoder || 'cpu';
  previewSeq += 1; // unique name each time (old temp file may still be open)
  payload.outPath = path.join(os.tmpdir(), `vhs-preview-${process.pid}-${previewSeq}.mp4`);
  await renderPreview(payload, {});
  return payload.outPath;
});

handleJob('export:run', async (_e, payload) => {
  payload.encoder = settings.load().encoder || 'cpu'; // single source of truth
  return keepAwake(() => exportVideo(payload, {
    onProgress: (p) => sendToWindow('export:progress', p),
    onStatus: (s) => sendToWindow('export:status', s),
    onFallback: (enc) => sendToWindow('export:status',
      `${String(enc).toUpperCase()} encoding failed — finishing on the CPU.`),
  }));
});

// Kills whatever ffmpeg is running and blocks the job from starting its next
// step. Safe to call when nothing is running.
ipcMain.handle('job:abort', () => cancelJob());

// Cut points as text. No encoding, so this is instant even on a long tape.
ipcMain.handle('cutpoints:save', async (_e, payload) => {
  const files = cutpoints.build(payload);
  if (!files.length) return { written: [] };
  fs.mkdirSync(payload.outputDir, { recursive: true });
  const written = [];
  for (const f of files) {
    const target = path.join(payload.outputDir, f.name);
    fs.writeFileSync(target, f.body, 'utf8');
    written.push(target);
  }
  return { written };
});

handleJob('proxy:ensure', async (_e, { filePath, duration }) => {
  const s = settings.load();
  const cap = (s.proxyCacheCapGB || 0) * 1024 * 1024 * 1024;
  return ensureProxy(filePath, {
    onProgress: (secs) =>
      sendToWindow('proxy:progress', duration ? Math.min(1, secs / duration) : 0),
  }, { cacheCapBytes: cap, encoder: s.proxyEncoder });
});

// --- settings + cache + encoder ---
ipcMain.handle('settings:get', () => settings.load());
ipcMain.handle('settings:set', (_e, partial) => {
  const merged = settings.save(partial);
  if (Object.prototype.hasOwnProperty.call(partial, 'updateChannel')) {
    updater.setUpdateChannel(merged.updateChannel);
  }
  // Keep the native window background in step with the theme, so a resize or
  // a maximize never exposes the previous theme's color at the edges.
  if (win && !win.isDestroyed()) {
    try {
      win.setBackgroundColor(theme.background(theme.resolve(merged, nativeTheme.shouldUseDarkColors)));
    } catch (_) { /* window background is cosmetic; never fail a settings write on it */ }
  }
  return merged;
});
// Synchronous because the renderer reads these in a head script, before the
// first paint, to apply the saved theme without a flash of the default one.
// They also live here rather than in preload because a sandboxed preload
// cannot require src/theme.js.
ipcMain.on('settings:getSync', (e) => { e.returnValue = settings.load(); });
ipcMain.on('theme:listSync', (e) => { e.returnValue = theme.list(); });
ipcMain.on('theme:resolveSync', (e, { settings: s, systemPrefersDark }) => {
  e.returnValue = theme.resolve(s, systemPrefersDark);
});
ipcMain.handle('proxy:cacheSize', () => cacheSize());
ipcMain.handle('proxy:clearCache', () => clearCache());

// Quick capability test: try a 1-frame encode with the given encoder.
function probeEncoder(encoder) {
  return new Promise((resolve) => {
    const map = {
      nvenc: 'h264_nvenc', qsv: 'h264_qsv', amf: 'h264_amf', cpu: 'libx264',
    };
    const codec = map[encoder] || 'libx264';
    const args = [
      '-hide_banner', '-f', 'lavfi', '-i', 'color=black:s=256x256:d=1',
      '-c:v', codec, '-f', 'null', process.platform === 'win32' ? 'NUL' : '/dev/null',
    ];
    const proc = spawn(FFMPEG, args);
    let err = '';
    proc.stderr.on('data', (d) => { err += d; });
    proc.on('error', () => resolve({ ok: false, error: 'failed to launch ffmpeg' }));
    proc.on('close', (code) => resolve(code === 0 ? { ok: true } : { ok: false, error: err.slice(-400) }));
  });
}

ipcMain.handle('encoder:test', (_e, encoder) => probeEncoder(encoder));

ipcMain.handle('shell:showItem', async (_e, p) => {
  shell.showItemInFolder(p);
});

// --- updates ---
ipcMain.handle('update:check', () => updater.check());
ipcMain.handle('update:download', () => updater.download());
ipcMain.handle('update:install', () => updater.install());
