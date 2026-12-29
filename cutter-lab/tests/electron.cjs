// Usage: node tests/electron.cjs production|beta VIDEO NEW_PRIVATE_RESULT.json
// Raw decisions only. Score separately, after validating the entire cohort.
'use strict';
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {execFileSync} = require('node:child_process');
const versions = new Map([
  ['production','c3ec6f738fa5a1ae32ab7d4b42d7a6f59b0ab54b'],
  ['beta','783c325a0f8c0e4d34e47c0aba76f1bd70db294a'],
]);

async function main([engine, video, output]) {
  const revision = versions.get(engine);
  if (!revision || !video || !output) throw Error('Expected production|beta VIDEO NEW_RESULT');
  const source = fs.realpathSync(video);
  const before = fs.statSync(source, {bigint:true});
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cutter-electron-'));
  try {
    for (const name of ['detect.js','ffmpeg.js']) {
      const code = execFileSync('git', ['show', `${revision}:src/${name}`], {cwd:__dirname});
      fs.writeFileSync(path.join(dir, name), code, {flag:'wx'});
    }
    const {detect} = require(path.join(dir,'detect.js'));
    let progress = 0;
    const start = performance.now();
    const {segments, duration, stats, opts} = await detect(source, {}, {
      onProgress: fraction => { progress = fraction; }
    });
    const elapsedSeconds = (performance.now()-start)/1000;
    const after = fs.statSync(source, {bigint:true});
    if (before.size!==after.size || before.mtimeNs!==after.mtimeNs || before.ino!==after.ino)
      throw Error('Source changed during scan');
    if (!(duration>0) || !Number.isFinite(duration) || !(progress>0) || (1-progress)*duration>0.5)
      throw Error(`Incomplete FFmpeg clock: ${progress} of ${duration}s`);
    const result = {engine, revision, duration, progress, elapsedSeconds,
      realtimeRatio:elapsedSeconds/duration, stats, opts, segments};
    fs.writeFileSync(output, JSON.stringify(result), {flag:'wx',mode:0o600});
  } finally {
    fs.rmSync(dir,{recursive:true,force:true});
  }
}
main(process.argv.slice(2)).catch(error=>{console.error(error.message);process.exitCode=1;});
