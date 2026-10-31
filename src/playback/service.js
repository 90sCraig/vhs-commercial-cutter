const fs = require('node:fs');
const path = require('node:path');
const { fileURLToPath } = require('node:url');
const { MpvPlayback } = require('./mpv');
const { previewFilters } = require('./effects');

function findMpv(root, resources = root) {
  return [path.join(resources, 'mpv/mpv.exe'), path.join(root, 'vendor/mpv-msys2/mpv.exe'), path.join(root, 'vendor/mpv/mpv.exe'),
    path.join(root, 'output/mpv-runtime/mpv.exe')].find(p => fs.existsSync(p)) || null;
}

// Owns the native process and serializes source/transport changes. Renderer
// code sends only these explicit operations, never raw mpv commands.
class PlaybackService {
  constructor(binary, send, create = binary => new MpvPlayback(binary)) {
    this.binary = binary; this.send = send; this.create = create;
    this.queue = Promise.resolve(); this.id = null; this.requestedId = null;
    this.source = null; this.range = false; this.player = null;
  }
  async ensure() {
    if (this.player && !this.player.closed && !this.player.failure) return this.player;
    if (!this.binary) throw new Error('mpv is unavailable. Select Built-in player in Settings.');
    const player = await this.create(this.binary);
    this.player = player;
    player.on('event', e => {
      if (this.player !== player || !this.id) return;
      if (e.event === 'property-change') this.send({ id: this.id, type: 'property', name: e.name, value: e.data });
      if (e.event === 'end-file' && e.reason === 'error') this.send({ id: this.id, type: 'error', message: 'mpv could not play this file. Use Reload player to retry.' });
    });
    player.on('closed', () => {
      if (this.player === player && this.id) this.send({ id: this.id, type: 'error', message: 'Video window closed. Use Reload player to reopen it.' });
    });
    await player.start();
    return player;
  }
  enqueue(fn) {
    const next = this.queue.catch(() => {}).then(fn);
    this.queue = next;
    return next;
  }
  waitFor(player, event) {
    let cleanup;
    const promise = new Promise((resolve, reject) => {
      const done = e => {
        if (e.event === event) { cleanup(); resolve(e); }
        else if (e.event === 'end-file' && e.reason === 'error') { cleanup(); reject(new Error('mpv failed to open the video')); }
      };
      const closed = () => { cleanup(); reject(new Error('mpv window closed')); };
      const timer = setTimeout(() => { cleanup(); reject(new Error('Video operation timed out. Use Reload player to retry.')); }, 15000);
      cleanup = () => { clearTimeout(timer); player.removeListener('event', done); player.removeListener('closed', closed); };
      player.on('event', done); player.once('closed', closed);
    });
    // Install a rejection handler immediately; the caller may still be awaiting
    // mpv's command reply when a file/error event arrives.
    promise.catch(() => {});
    return { promise, cancel: () => cleanup() };
  }
  async load(player, start = 0, end = null, paused = true) {
    const loaded = this.waitFor(player, 'file-loaded');
    try { await player.load(this.source, start, end); await loaded.promise; }
    finally { loaded.cancel(); }
    this.range = end != null;
    await player.pause(paused);
  }
  open(url, id) {
    if (typeof id !== 'string' || !id || id.length > 150) throw new Error('Invalid playback request');
    const source = url.startsWith('file:') ? fileURLToPath(url) : path.resolve(url);
    if (!fs.statSync(source).isFile()) throw new Error('Video file is unavailable');
    this.requestedId = id;
    return this.enqueue(async () => {
      if (id !== this.requestedId) return;
      const player = await this.ensure();
      this.id = null; this.source = source;
      if (this.effectsActive) {
        await player.command(['set_property', 'vf', []]);
        await player.command(['set_property', 'hwdec', 'auto-safe']);
        this.effectsActive = false;
      }
      await this.load(player);
      if (id !== this.requestedId) return;
      this.id = id;
      const get = async name => { try { return await player.get(name); } catch (_) { return null; } };
      const snapshot = { duration: await get('duration'), time: await get('time-pos'),
        width: await get('video-params/w'), height: await get('video-params/h') };
      this.send({ id, type: 'loaded', ...snapshot });
      return snapshot;
    });
  }
  action(id, action, value) {
    return this.enqueue(async () => {
      if (id !== this.id || id !== this.requestedId) return;
      const p = await this.ensure();
      const time = n => { if (!Number.isFinite(n) || n < 0) throw new Error('Invalid playback time'); return n; };
      if (action === 'seek') {
        const t = time(value), paused = await p.get('pause');
        if (this.range) await this.load(p, t, null, paused);
        else {
          const settled = this.waitFor(p, 'playback-restart');
          try { await p.seek(t); await settled.promise; } finally { settled.cancel(); }
        }
        this.send({ id, type: 'seeked', time: t });
      } else if (action === 'range') {
        const start = time(value.start), end = time(value.end);
        if (end <= start) throw new Error('Invalid preview range');
        await this.load(p, start, end, false);
        this.send({ id, type: 'seeked', time: start });
      } else if (action === 'play') {
        if (await p.get('eof-reached')) {
          const start = this.range ? await p.get('time-pos') : 0;
          await this.load(p, start, null, false);
        } else await p.pause(false);
      } else if (action === 'pause') await p.pause(true);
      else if (action === 'step') { await p.step(value < 0 ? -1 : 1); }
      else if (action === 'audioDelay') {
        if (!Number.isFinite(value) || Math.abs(value) > 1) throw new Error('Invalid audio offset');
        await p.command(['set_property', 'audio-delay', value]);
      } else if (action === 'effects') {
        const filters = previewFilters(value);
        // Copy decoding exposes frames to CPU filters; use direct decoding again
        // when comparing against the original. Do not change export settings.
        try {
          if (filters.length) await p.command(['set_property', 'hwdec', 'auto-copy']);
          await p.command(['set_property', 'vf', filters]);
          this.effectsActive = filters.length > 0;
          if (!filters.length) await p.command(['set_property', 'hwdec', 'auto-safe']);
        } catch (error) {
          await p.command(['set_property', 'vf', []]).catch(() => {});
          await p.command(['set_property', 'hwdec', 'auto-safe']).catch(() => {});
          throw error;
        }
      } else if (action === 'mute') await p.command(['set_property', 'mute', !!value]);
      else throw new Error('Unsupported playback action');
    });
  }
  close() {
    this.requestedId = null; this.id = null;
    const player = this.player; this.player = null;
    return player?.close();
  }
}
module.exports = { PlaybackService, findMpv };


