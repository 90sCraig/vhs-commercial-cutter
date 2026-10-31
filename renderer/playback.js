// Common transport surface used by the editor. The browser element remains the
// fallback; this adapter supplies equivalent media events for native playback.
class NativePlayer extends EventTarget {
  constructor(element, api) {
    super(); this.element = element; this.api = api; this.native = true;
    this._src = ''; this.id = ''; this._time = 0; this._paused = true;
    this.duration = 0; this.videoWidth = 0; this.videoHeight = 0;
    this.readyState = 0; this.seeking = false; this.error = null;
    this.operation = Promise.resolve(); this.serial = 0;
    this.prefix = `${Date.now()}-${Math.random()}`;
    api.onPlaybackState(message => this.receive(message));
  }
  get style() { return this.element.style; }
  get classList() { return this.element.classList; }
  focus(...args) { this.element.focus(...args); }
  emit(type) { this.dispatchEvent(new Event(type)); }
  fail(e) { this.error = e; this.emit('error'); }
  receive(m) {
    if (m.id !== this.id) return;
    if (m.type === 'error') { this._paused = true; this.fail(new Error(m.message)); return; }
    if (m.type === 'loaded') {
      this.duration = m.duration || 0; this.videoWidth = m.width || 0; this.videoHeight = m.height || 0;
      this.readyState = 4; this._time = m.time || 0; this._paused = true;
      this.emit('loadedmetadata'); this.emit('timeupdate');
    }
    if (m.type === 'seeked') { this._time = m.time; this.seeking = false; this.emit('seeked'); this.emit('timeupdate'); }
    if (m.type !== 'property') return;
    if (m.name === 'time-pos' && Number.isFinite(m.value)) { this._time = m.value; this.emit('timeupdate'); }
    if (m.name === 'pause') { this._paused = m.value; this.emit(m.value ? 'pause' : 'playing'); this.emit('timeupdate'); }
    if (m.name === 'seeking') { this.seeking = !!m.value; this.emit(m.value ? 'seeking' : 'seeked'); }
    if (m.name === 'eof-reached' && m.value) { this._paused = true; this.emit('ended'); this.emit('timeupdate'); }
  }
  get src() { return this._src; }
  get currentSrc() { return this._src; }
  set src(url) {
    this._src = url; this.id = `${this.prefix}-${++this.serial}`;
    this.readyState = 0; this._time = 0; this._paused = true; this.seeking = false; this.error = null;
    const id = this.id;
    this.operation = this.api.playbackOpen(url, id).catch(e => { if (id === this.id) this.fail(e); });
  }
  get currentTime() { return this._time; }
  set currentTime(t) {
    if (!Number.isFinite(t)) return;
    this.seeking = true; this._time = t;
    this.send('seek', t).catch(() => {});
  }
  get paused() { return this._paused; }
  send(action, value) {
    const id = this.id;
    const next = this.operation.then(() => {
      if (id === this.id) return this.api.playbackAction(id, action, value);
    });
    this.operation = next.catch(e => { if (id === this.id && action !== 'effects') this.fail(e); });
    return next;
  }
  play() { this._paused = false; return this.send('play'); }
  pause() { this._paused = true; this.send('pause').catch(() => {}); }
  fastSeek(t) { this.currentTime = t; }
  step(dir) { return this.send('step', dir); }
  effects(settings) { return this.send('effects', settings); }
  audioDelay(seconds) { return this.send('audioDelay', seconds); }
  playRange(start, end) { this.seeking = true; return this.send('range', { start, end }); }
  load() { this.src = this._src; }
}
if (typeof module !== 'undefined') module.exports = { NativePlayer };
else window.NativePlayer = NativePlayer;


