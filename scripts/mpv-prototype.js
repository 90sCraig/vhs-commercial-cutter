// Separate prototype: reads existing sessions, never saves or changes them.
const { app, BrowserWindow, ipcMain, dialog, screen } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const { MpvPlayback } = require('../src/playback/mpv');
const sessions = require('../src/sessions');
const root = path.resolve(__dirname, '..');
app.setName('VHS Cutter mpv Prototype');
app.setPath('userData', path.join(root, 'output/mpv-prototype-profile'));
let controls, player, source = null, segments = [], duration = 0;
let lastUpdate = 0;
const media = {};
function send() {
  if (controls && !controls.isDestroyed()) controls.webContents.send('prototype:state', { ...media, duration, source });
}
async function open(file) {
  if (!file || !fs.statSync(file).isFile()) throw new Error('Choose a video file');
  source = file;
  let session = null;
  try { session = sessions.load(path.join(app.getPath('appData'), 'VHS Commercial Cutter', 'sessions'), file); }
  catch (e) { media.notice = `Saved session could not be read: ${e.message}`; }
  segments = session?.segments.filter(s => s.keep) || [];
  duration = session?.duration || 0;
  await player.pause(true);
  await player.load(file);
  send();
  return { source, duration, segments, notice: media.notice || '', restored: !!session };
}
function number(n) { if (!Number.isFinite(n) || n < 0) throw new Error('Invalid time'); return n; }
ipcMain.handle('prototype:open', async () => {
  const choice = await dialog.showOpenDialog(controls, { properties: ['openFile'], filters: [{ name: 'Video', extensions: ['mkv','mp4','avi','mov','ts','m2ts','mpg','mpeg'] }] });
  return choice.canceled ? null : open(choice.filePaths[0]);
});
ipcMain.handle('prototype:initial', async () => {
  const file = process.argv[2];
  return file ? open(file) : null;
});
ipcMain.handle('prototype:action', async (_e, action, value) => {
  if (!player || !source) throw new Error('Open a tape first');
  if (action === 'toggle') return player.pause(!(await player.get('pause')));
  if (action === 'pause') return player.pause(true);
  if (action === 'step') return player.step(value < 0 ? -1 : 1);
  if (action === 'seek') {
    const t = number(value);
    if (duration && t > duration) throw new Error('Time is beyond the tape');
    await player.pause(true); await player.load(source, t); return;
  }
  if (action === 'edge') {
    const { index, side } = value || {};
    const seg = segments[index];
    if (!seg || !['start','end'].includes(side)) throw new Error('Choose a saved break');
    const edge = seg[side];
    const start = Math.max(0, edge - 6), end = Math.min(duration || Infinity, edge + 6);
    await player.load(source, start, end); await player.pause(false);
    return { start, end };
  }
  throw new Error('Unsupported playback action');
});
app.whenReady().then(async () => {
  const area = screen.getDisplayNearestPoint(screen.getCursorScreenPoint()).workArea;
  controls = new BrowserWindow({ x: area.x + 10, y: area.y + 10, width: 450, height: Math.min(840, area.height - 20), title: 'VHS Cutter — mpv review prototype',
    backgroundColor: '#161918', webPreferences: { preload: path.join(__dirname, 'mpv-prototype/preload.js'), contextIsolation: true, nodeIntegration: false } });
  controls.setMenuBarVisibility(false);
  // A native mpv window avoids the Chromium child surface covering --wid video.
  // Native embedding remains a separate acceptance check for production.
  player = new MpvPlayback(path.join(root, 'output/mpv-runtime/mpv.exe'));
  player.on('event', e => {
    if (e.event === 'property-change') {
      media[e.name] = e.data;
      if (e.name === 'duration' && e.data > 0 && !duration) duration = e.data;
      if (Date.now() - lastUpdate > 100 || e.name !== 'time-pos') { lastUpdate = Date.now(); send(); }
    }
    if (e.event === 'end-file' && e.reason === 'error') { media.notice = 'mpv could not play this file'; send(); }
  });
  player.on('closed', () => { media.notice = 'The mpv player closed. Reopen the prototype to reconnect.'; send(); });
  controls.on('closed', () => { player.close(); });
  try { await player.start(); await controls.loadFile(path.join(__dirname, 'mpv-prototype/index.html')); }
  catch (e) { dialog.showErrorBox('mpv prototype', e.message); app.quit(); }
});
app.on('window-all-closed', () => app.quit());
app.on('before-quit', () => { player?.close(); });
