const { test } = require('node:test');
const assert = require('node:assert/strict');
const { MpvPlayback } = require('../src/playback/mpv');

test('mpv adapter matches fragmented and coalesced responses by request id', async () => {
  const p = new MpvPlayback('unused');
  const writes = [];
  p.socket = { destroyed: false, write: text => writes.push(JSON.parse(text)) };
  const first = p.get('time-pos'), second = p.get('pause');
  p.accept(Buffer.from('{"request_id":2,"error":"success","data":true}\n{"request_'));
  p.accept(Buffer.from('id":1,"error":"success","data":11235.25}\n'));
  assert.equal(await first, 11235.25);
  assert.equal(await second, true);
  assert.equal(writes[0].command[1], 'time-pos');
  assert.equal(p.pending.size, 0);
});

test('mpv errors and disconnect reject pending requests rather than hanging', async () => {
  const p = new MpvPlayback('unused');
  p.socket = { destroyed: false, write() {} };
  const first = assert.rejects(p.get('unavailable'), /property unavailable/);
  p.accept(Buffer.from('{"request_id":1,"error":"property unavailable"}\n'));
  await first;
  const second = assert.rejects(p.pause(true), /closed/);
  p.disconnect(new Error('closed'));
  await second;
  assert.equal(p.pending.size, 0);
});

test('mpv review ranges use source times and full-file loads clear the prior range', async () => {
  const p = new MpvPlayback('unused');
  const commands = [];
  p.command = async c => commands.push(c);
  await p.load('tape.mkv', 11235, 11247);
  await p.load('tape.mkv', 18000);
  await p.seek(7554);
  assert.deepEqual(commands, [
    ['loadfile','tape.mkv','replace',-1,{start:'11235',end:'11247'}],
    ['loadfile','tape.mkv','replace',-1,{start:'18000'}],
    ['seek',7554,'absolute+exact'],
  ]);
});

test('mpv property notifications stay separate from command replies', () => {
  const p = new MpvPlayback('unused');
  const events = [];
  p.on('event', e => events.push(e));
  p.accept(Buffer.from('not json\n{"event":"property-change","name":"time-pos","data":30}\n'));
  assert.equal(events.length, 1);
  assert.equal(events[0].data, 30);
});
