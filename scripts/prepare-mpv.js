// Recreate the pinned MSYS2 runtime from verified upstream package archives.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const manifestFile = path.join(root, 'docs/mpv-runtime-manifest.json');
const hash = file => crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
async function prepare() {
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  const dest = path.join(root, 'vendor/mpv-msys2');
  fs.mkdirSync(dest, { recursive: true });
  const cache = path.join(root, 'output/msys2/binary');
  fs.mkdirSync(cache, { recursive: true });
  for (const pkg of manifest.packages) {
    const archive = path.join(cache, path.basename(pkg.binaryUrl));
    if (!fs.existsSync(archive) || hash(archive) !== pkg.binarySha256) {
      if (!process.argv.includes('--download')) throw new Error(`Missing verified ${pkg.name}. Run npm run prepare:mpv -- --download.`);
      const response = await fetch(pkg.binaryUrl);
      if (!response.ok) throw new Error(`Download failed: ${pkg.binaryUrl}`);
      fs.writeFileSync(archive, Buffer.from(await response.arrayBuffer()));
    }
    if (hash(archive) !== pkg.binarySha256) throw new Error(`Checksum mismatch: ${pkg.name}`);
    const unpacked = path.join(root, 'output/mpv-staging', pkg.name);
    fs.mkdirSync(unpacked, { recursive: true });
    execFileSync('tar', ['-xf', archive, '-C', unpacked]);
    const buildinfo = fs.readFileSync(path.join(unpacked, '.BUILDINFO'), 'utf8');
    if (!buildinfo.includes(`pkgbuild_sha256sum = ${pkg.recipeSha256}`)) throw new Error(`Build recipe mismatch: ${pkg.name}`);
    for (const file of manifest.files.filter(f => f.package === pkg.name)) {
      const source = path.join(unpacked, 'ucrt64/bin', file.name);
      if (hash(source) !== file.sha256) throw new Error(`Runtime mismatch: ${file.name}`);
      fs.copyFileSync(source, path.join(dest, file.name));
    }
    const licenses = path.join(unpacked, 'ucrt64/share/licenses');
    if (fs.existsSync(licenses)) fs.cpSync(licenses, path.join(dest, 'licenses', pkg.name), { recursive: true });
    fs.mkdirSync(path.join(dest, 'build-info'), { recursive: true });
    fs.copyFileSync(path.join(unpacked, '.BUILDINFO'), path.join(dest, 'build-info', `${pkg.name}.txt`));
  }
  fs.copyFileSync(manifestFile, path.join(dest, 'RUNTIME-MANIFEST.json'));
  fs.copyFileSync(path.join(root, 'docs/mpv-packaging.md'), path.join(dest, 'BUILD-NOTES.md'));
  console.log(`Verified ${manifest.files.length} mpv runtime files and ${manifest.packages.length} package build records.`);
}
prepare().catch(e => { console.error(e.message); process.exitCode = 1; });
