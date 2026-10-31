const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

test('late job progress is ignored after the window or renderer is destroyed', () => {
  const main = fs.readFileSync(path.join(__dirname, '../main.js'), 'utf8');
  const start = main.indexOf('function sendToWindow(');
  const end = main.indexOf('\n}', start) + 2;
  const sent = [];
  const context = vm.createContext({ win: undefined });
  vm.runInContext(main.slice(start, end), context);
  const send = () => vm.runInContext("sendToWindow('proxy:progress', 0.5)", context);
  send();
  context.win = { isDestroyed: () => true, get webContents() { throw new Error('Destroyed window accessed'); } };
  send();
  context.win = { isDestroyed: () => false, webContents: {
    isDestroyed: () => true, send() { throw new Error('Destroyed renderer accessed'); },
  } };
  send();
  context.win.webContents = { isDestroyed: () => false, send: (...args) => sent.push(args) };
  send();
  assert.deepEqual(sent, [['proxy:progress', 0.5]]);
});
