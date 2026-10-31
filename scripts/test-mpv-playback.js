// Live diagnostic, intentionally separate from npm test. Does not alter sources or edits.
const fs = require('node:fs');
const path = require('node:path');
const { MpvPlayback } = require('../src/playback/mpv');
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(fn, timeout = 20000) {
  const start = Date.now();
  while (Date.now() - start < timeout) {
    try { if (await fn()) return Date.now() - start; } catch (_) {}
    await sleep(100);
  }
  throw new Error('Playback did not reach the requested state within 20 seconds');
}
async function main() {
  const input = process.argv[2];
  if (!input) throw new Error('Pass a local source video path');
  const mpv = new MpvPlayback(path.resolve('output/mpv-runtime/mpv.exe'));
  const results = { source: input, testedAt: new Date().toISOString(), seeks: [] };
  try {
    await mpv.start();
    results.version = await mpv.get('mpv-version');
    await mpv.load(input);
    await until(async () => (await mpv.get('duration')) > 0);
    results.duration = await mpv.get('duration');
    for (const target of [30, 1597, 7554, 11235, 18000, 23000, 11235, 1597]) {
      if (target >= results.duration) continue;
      await mpv.pause(true);
      const start = Date.now();
      await mpv.seek(target);
      await until(async () => !(await mpv.get('seeking')) && Math.abs((await mpv.get('time-pos')) - target) < 0.1);
      const seekMs = Date.now() - start;
      const before = await mpv.get('time-pos');
      await mpv.pause(false);
      await sleep(1200);
      const after = await mpv.get('time-pos');
      if (after - before < 0.4) throw new Error(`Playback stalled at ${target}`);
      await mpv.pause(true);
      const row = { target, seekMs, before, after };
      results.seeks.push(row);
      console.log(JSON.stringify(row));
    }
    const before = await mpv.get('time-pos');
    await mpv.step(1); await sleep(300);
    const forward = await mpv.get('time-pos');
    await mpv.step(-1); await sleep(300);
    const backward = await mpv.get('time-pos');
    if (!(forward > before && backward < forward)) throw new Error('Frame stepping did not move in both directions');
    results.frames = { before, forward, backward };
    results.hwdec = await mpv.get('hwdec-current');
    results.passed = true;
  } catch (e) { results.passed = false; results.error = e.message; process.exitCode = 1; }
  finally { await mpv.close(); }
  fs.writeFileSync('output/mpv-playback-results.json', JSON.stringify(results, null, 2));
  console.log(JSON.stringify(results));
}
main().catch(e => { console.error(e); process.exitCode = 1; });
