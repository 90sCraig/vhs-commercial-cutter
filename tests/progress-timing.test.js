const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

function harness() {
  let now = 0;
  const elements = new Map();
  const intervals = new Map();
  let nextId = 0;
  const get = (id) => {
    if (!elements.has(id)) elements.set(id, {
      textContent: '', style: {}, classList: { add() {}, remove() {} },
    });
    return elements.get(id);
  };
  const context = vm.createContext({
    $: get, performance: { now: () => now },
    fmtTime: (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`,
    setInterval: (fn) => { intervals.set(++nextId, fn); return nextId; },
    clearInterval: (id) => intervals.delete(id),
  });
  const source = fs.readFileSync(path.join(__dirname, '../renderer/renderer.js'), 'utf8');
  vm.runInContext(source.slice(source.indexOf('let overlayTiming ='), source.indexOf('// ---- wiring')), context);
  return { get, intervals, run: (s) => vm.runInContext(s, context),
    advance(ms) { now += ms; for (const tick of intervals.values()) tick(); } };
}

test('detection shows elapsed time during startup and estimates remaining from measured progress', () => {
  const h = harness();
  h.run("showOverlay('Detecting', '', true)");
  h.advance(5000);
  assert.equal(h.get('overlayElapsed').textContent, 'Elapsed 0:05');
  assert.equal(h.get('overlayRemaining').textContent, 'Remaining: estimating…');
  h.advance(5000);
  h.run('setBar(0.25)');
  assert.equal(h.get('overlayRemaining').textContent, 'About 0:30 remaining');
  h.advance(16000);
  assert.equal(h.get('overlayRemaining').textContent, 'Remaining: recalculating…');
  h.run('setBar(1)');
  assert.equal(h.get('overlayRemaining').textContent, 'Finishing…');
});

test('retry resets estimate without resetting elapsed; closing clears timers and a new job starts fresh', () => {
  const h = harness();
  h.run("showOverlay('Detecting', '', true)");
  h.advance(20000);
  h.run('setBar(0.5); setBar(0)');
  assert.equal(h.get('overlayElapsed').textContent, 'Elapsed 0:20');
  assert.equal(h.get('overlayRemaining').textContent, 'Remaining: estimating…');
  h.run('hideOverlay()');
  assert.equal(h.intervals.size, 0);
  h.run("showOverlay('Exporting', '')");
  assert.equal(h.get('overlayElapsed').textContent, 'Elapsed 0:00');
  assert.equal(h.get('overlayRemaining').textContent, '');
  assert.equal(h.get('overlayBar').style.width, '0%');
  assert.equal(h.intervals.size, 1);
});
