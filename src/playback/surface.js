const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
class VideoSurface {
  constructor(root, resources, window) {
    this.binary = [path.join(resources, 'native/video-host.exe'), path.join(root, 'vendor/native/video-host.exe')].find(p => fs.existsSync(p));
    this.window = window; this.bounds = null;
  }
  async start() {
    if (this.child && this.handle) return this.handle;
    if (!this.binary) throw new Error('Embedded video surface is unavailable');
    const win = this.window();
    if (!win || win.isDestroyed()) throw new Error('Editor closed');
    const handle = win.getNativeWindowHandle().readUInt32LE(0);
    const child = this.child = spawn(this.binary, [String(handle)], { windowsHide: true, stdio: ['pipe','pipe','ignore'] });
    child.stdin.on('error', () => {});
    this.handle = await new Promise((resolve, reject) => {
      let text = '';
      const timer = setTimeout(() => { child.kill(); reject(new Error('Video surface timed out')); }, 5000);
      const fail = () => { clearTimeout(timer); reject(new Error('Video surface closed')); };
      child.once('error', fail); child.once('exit', fail);
      child.stdout.on('data', data => {
        text += data;
        if (!text.includes('\n')) return;
        clearTimeout(timer); child.removeListener('error', fail); child.removeListener('exit', fail);
        const id = Number(text.trim());
        if (!Number.isSafeInteger(id) || id <= 0) reject(new Error('Invalid video surface'));
        else resolve(id);
      });
    });
    child.on('error', () => {});
    child.on('exit', () => { if (this.child === child) { this.child = null; this.handle = null; } });
    this.update(this.bounds);
    return this.handle;
  }
  update(bounds) {
    if (!bounds || !['x','y','width','height','scale'].every(k => Number.isFinite(bounds[k]))) return;
    this.bounds = bounds;
    if (!this.child || !this.handle || this.child.stdin.destroyed) return;
    const scale = Math.max(0.5, Math.min(8, bounds.scale));
    const values = ['x','y','width','height'].map(k => Math.round(Math.max(0, Math.min(20000, bounds[k])) * scale));
    this.child.stdin.write(values.join(' ') + ' ' + (bounds.visible ? '1' : '0') + '\n');
  }
  close() { const child = this.child; this.child = null; this.handle = null; child?.stdin.end(); }
}
module.exports = { VideoSurface };
