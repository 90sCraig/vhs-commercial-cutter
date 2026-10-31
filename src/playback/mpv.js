// Playback-only adapter. mpv runs locally; no renderer receives arbitrary commands.
const net = require('node:net');
const { spawn } = require('node:child_process');
const { randomUUID } = require('node:crypto');
const { EventEmitter } = require('node:events');

class MpvPlayback extends EventEmitter {
  constructor(binary, options = {}) {
    super();
    this.binary = binary;
    this.options = options;
    this.pending = new Map();
    this.nextId = 0;
    this.buffer = '';
    this.closed = false;
  }
  async start() {
    this.pipe = `\\\\.\\pipe\\vhs-mpv-${randomUUID()}`;
    const args = ['--no-config', '--idle=yes', '--keep-open=yes', '--pause=yes',
      '--hwdec=auto-safe', '--force-window=yes', '--no-terminal', '--no-input-terminal',
      '--title=VHS Commercial Cutter — mpv preview', `--input-ipc-server=${this.pipe}`,
      `--geometry=${this.options.geometry || '960x540'}`, '--autofit=960x540'];
    if (this.options.windowId) args.push(`--wid=${this.options.windowId}`, '--vo=gpu', '--gpu-context=d3d11', '--d3d11-output-mode=window', '--osc=no', '--input-default-bindings=no');
    this.child = spawn(this.binary, args, { windowsHide: !!this.options.windowId, stdio: 'ignore' });
    this.child.on('error', (e) => { this.failure = e; this.disconnect(e); });
    this.child.on('exit', (code) => {
      this.failure = new Error(`mpv closed (${code})`);
      this.disconnect(this.failure);
      this.emit('closed');
    });
    const deadline = Date.now() + 10000;
    while (!this.socket) {
      if (this.failure) throw this.failure;
      try {
        this.socket = await new Promise((resolve, reject) => {
          const socket = net.createConnection(this.pipe);
          socket.once('error', reject);
          socket.once('connect', () => { socket.removeListener('error', reject); resolve(socket); });
        });
      } catch (e) {
        if (Date.now() >= deadline) { this.child.kill(); throw e; }
        await new Promise(resolve => setTimeout(resolve, 100));
      }
    }
    this.socket.on('data', chunk => this.accept(chunk));
    this.socket.on('error', e => this.disconnect(e));
    this.socket.on('close', () => this.disconnect(new Error('mpv connection closed')));
    for (const [i, name] of ['time-pos', 'duration', 'pause', 'seeking', 'eof-reached', 'hwdec-current', 'avsync'].entries()) {
      await this.command(['observe_property', i + 1, name]);
    }
  }
  accept(chunk) {
    this.buffer += chunk.toString('utf8');
    let newline;
    while ((newline = this.buffer.indexOf('\n')) >= 0) {
      const line = this.buffer.slice(0, newline);
      this.buffer = this.buffer.slice(newline + 1);
      let message;
      try { message = JSON.parse(line); } catch (_) { continue; }
      if (message.request_id != null) {
        const request = this.pending.get(message.request_id);
        if (!request) continue;
        this.pending.delete(message.request_id);
        clearTimeout(request.timer);
        if (message.error === 'success') request.resolve(message.data);
        else request.reject(new Error(`mpv: ${message.error}`));
      } else this.emit('event', message);
    }
  }
  command(command) {
    if (this.closed || !this.socket || this.socket.destroyed) return Promise.reject(new Error('mpv is not connected'));
    const request_id = ++this.nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { this.pending.delete(request_id); reject(new Error('mpv command timed out')); }, 10000);
      this.pending.set(request_id, { resolve, reject, timer });
      this.socket.write(JSON.stringify({ command, request_id }) + '\n');
    });
  }
  get(name) { return this.command(['get_property', name]); }
  async load(file, start = 0, end = null) {
    const options = { start: String(start) };
    if (end != null) options.end = String(end);
    return this.command(['loadfile', file, 'replace', -1, options]);
  }
  seek(seconds) { return this.command(['seek', seconds, 'absolute+exact']); }
  pause(paused) { return this.command(['set_property', 'pause', !!paused]); }
  step(direction) { return this.command([direction < 0 ? 'frame-back-step' : 'frame-step']); }
  disconnect(error) {
    for (const request of this.pending.values()) { clearTimeout(request.timer); request.reject(error); }
    this.pending.clear();
  }
  async close() {
    if (this.closed) return;
    try { await this.command(['quit']); } catch (_) {}
    this.closed = true;
    this.socket?.destroy();
    if (this.child && this.child.exitCode == null) this.child.kill();
  }
}

module.exports = { MpvPlayback };
