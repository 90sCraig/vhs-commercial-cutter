const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

function proxyHarness(failures = []) {
  const calls = [];
  const removed = [];
  const renamed = [];
  const context = {
    module: { exports: {} },
    require(name) {
      if (name === 'electron') return { app: { getPath: () => 'cache' } };
      if (name === 'fs') return {
        mkdirSync() {}, existsSync: () => false,
        statSync: () => ({ size: 100, mtimeMs: 1000 }),
        unlinkSync: (p) => removed.push(p), renameSync: (...args) => renamed.push(args),
      };
      if (name === './ffmpeg') return { runFfmpeg: async (args) => {
        calls.push(args);
        const failure = failures.shift();
        if (failure) throw failure;
      } };
      if (name === './encoders') return require('../src/encoders');
      return require(name);
    },
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../src/proxy.js'), 'utf8'), context);
  return { ...context.module.exports, calls, removed, renamed };
}

test('preview encoder is independent, preserves timestamps and shares cached output', async () => {
  const h = proxyHarness();
  const cpu = await h.ensureProxy('tape.mkv');
  const gpu = await h.ensureProxy('tape.mkv', {}, { encoder: 'nvenc' });
  assert.equal(cpu.path, gpu.path);
  assert.equal(h.calls[0][h.calls[0].indexOf('-c:v') + 1], 'libx264');
  assert.equal(h.calls[1][h.calls[1].indexOf('-c:v') + 1], 'h264_nvenc');
  assert.equal(h.calls[1][h.calls[1].indexOf('-cq') + 1], '37');
  assert.equal(h.calls[1][h.calls[1].indexOf('-fps_mode') + 1], 'passthrough');
  assert.equal(gpu.encoder, 'nvenc');
});

test('NVIDIA failure retries CPU and reports fallback, publishing only the completed result', async () => {
  const h = proxyHarness([new Error('GPU unavailable')]);
  const progress = [];
  const result = await h.ensureProxy('tape.mkv', { onProgress: (n) => progress.push(n) }, { encoder: 'nvenc' });
  assert.equal(h.calls.length, 2);
  assert.equal(h.calls[1][h.calls[1].indexOf('-c:v') + 1], 'libx264');
  assert.equal(result.fellBackToCpu, true);
  assert.equal(h.removed.length, 1);
  assert.equal(h.renamed.length, 1);
  assert.deepEqual(progress, [0]);
});

test('cancelling NVIDIA preview never starts a CPU retry or publishes a partial preview', async () => {
  const cancelled = Object.assign(new Error('Cancelled'), { cancelled: true });
  const h = proxyHarness([cancelled]);
  await assert.rejects(h.ensureProxy('tape.mkv', {}, { encoder: 'nvenc' }), /Cancelled/);
  assert.equal(h.calls.length, 1);
  assert.equal(h.renamed.length, 0);
  assert.equal(h.removed.length, 1);
});
