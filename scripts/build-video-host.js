const { execFileSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');
const root = path.resolve(__dirname, '..');
const folder = path.join(root, 'vendor/native');
fs.mkdirSync(folder, { recursive: true });
execFileSync(path.join(process.env.WINDIR || 'C:/Windows', 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'),
  ['/nologo', '/optimize+', '/target:exe', '/out:' + path.join(folder, 'video-host.exe'), path.join(root, 'src/playback/video-host.cs')], { stdio: 'inherit' });
