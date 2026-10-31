// One-command release: (optionally bump version) → build → create the GitHub
// release with the installer, portable, blockmap, and latest.yml.
//
// The test suite runs first; a failure stops the release before anything is
// bumped, built or published.
//
//   npm run release            # release the current package.json version
//   npm run release -- patch   # bump patch first (0.1.0 → 0.1.1), then release
//   npm run release -- minor   # 0.1.0 → 0.2.0
//   npm run release -- major   # 0.1.0 → 1.0.0
//
// Requires the GitHub CLI (gh) to be installed and authenticated (gh auth login).
const { spawnSync } = require('child_process');
const fs = require('fs');
const path = require('path');

const root = path.join(__dirname, '..');
const REPO = '90sCraig/vhs-commercial-cutter';

function run(cmd, args, shell = false) {
  const r = spawnSync(cmd, args, { stdio: 'inherit', cwd: root, shell });
  if (r.status !== 0) {
    console.error(`\n✗ Command failed: ${cmd} ${args.join(' ')}`);
    process.exit(1);
  }
}

function findGh() {
  const candidates = ['C:\\Program Files\\GitHub CLI\\gh.exe', 'gh'];
  for (const c of candidates) {
    const r = spawnSync(c, ['--version'], { shell: c === 'gh' });
    if (r.status === 0) return c;
  }
  console.error('✗ GitHub CLI (gh) not found. Install it and run: gh auth login');
  process.exit(1);
}

// Source assets are verified before any build or publication.
run('node', ['scripts/verify-mpv-sources.js']);

const gh = findGh();

// Tests first, and before the version bump rather than after. A failure here
// has to leave the tree exactly as it found it: bumping first means a red test
// aborts with package.json already edited, and the next run either releases a
// version nobody reviewed or needs the bump backed out by hand. Releases
// publish straight to users through auto-update, so this is the last place
// anything gets checked.
console.log('\n▶ Running tests\n');
run('npm', ['test'], true);

// Optional version bump.
const bump = process.argv[2];
if (bump) {
  if (!['patch', 'minor', 'major'].includes(bump)) {
    console.error(`✗ Unknown bump "${bump}". Use patch | minor | major, or omit.`);
    process.exit(1);
  }
  run('npm', ['version', bump, '--no-git-tag-version'], true);
}

const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
const version = pkg.version;
const tag = `v${version}`;
const prerelease = version.includes('-');
// GitHub builds generate latest.yml; electron-updater supports this fallback
// for prereleases, which remain gated by the user's Beta channel setting.
const channelFile = 'latest.yml';
console.log(`\n▶ Releasing ${tag}\n`);

// Build (generates latest.yml via the publish config; does not upload).
run('node', ['scripts/build-video-host.js']);
run('node', ['scripts/prepare-mpv.js']);
run('npx', ['electron-builder', '--publish', 'never'], true);

// Collect the artifacts the updater needs.
const dist = path.join(root, 'dist');
// These must match build.nsis.artifactName / build.portable.artifactName.
const names = [
  `VHS-Commercial-Cutter-Setup-${version}.exe`,
  `VHS-Commercial-Cutter-Setup-${version}.exe.blockmap`,
  channelFile,
  `VHS-Commercial-Cutter-Portable-${version}.exe`,
];
const sourceAssets = JSON.parse(fs.readFileSync(path.join(root, 'docs/mpv-source-assets.json'), 'utf8')).assets;
names.push(...sourceAssets.map(a => a.file));
const files = names.map((n) => path.join(dist, n));
for (const f of files) {
  if (!fs.existsSync(f)) { console.error(`✗ Missing build artifact: ${f}`); process.exit(1); }
}

// Release notes come from the matching "## <version>" section of CHANGELOG.md
// when there is one, so the GitHub release says what changed instead of just
// repeating its own version number.
function notesFor(v) {
  const changelog = path.join(root, 'CHANGELOG.md');
  if (!fs.existsSync(changelog)) return null;
  const lines = fs.readFileSync(changelog, 'utf8').split(/\r?\n/);
  const start = lines.findIndex((l) => l.trim() === `## ${v}`);
  if (start === -1) return null;
  let end = lines.length;
  for (let i = start + 1; i < lines.length; i++) {
    if (lines[i].startsWith('## ')) { end = i; break; }
  }
  return lines.slice(start + 1, end).join('\n').trim() || null;
}

const notes = notesFor(version);
if (!notes) console.warn(`⚠ No CHANGELOG.md section for ${version} — publishing a bare note.`);
const notesArgs = ['--notes', `Release ${version}.`];
if (notes) {
  const notesFile = path.join(dist, 'release-notes.md');
  fs.writeFileSync(notesFile, notes, 'utf8');
  notesArgs.length = 0;
  notesArgs.push('--notes-file', notesFile);
}

// Create the GitHub release (published, not a draft).
run(gh, [
  'release', 'create', tag, ...files,
  '--repo', REPO,
  '--title', `VHS Commercial Cutter ${version}`,
  '--verify-tag',
  ...(prerelease ? ['--prerelease', '--latest=false'] : []),
  ...notesArgs,
], false);

console.log(`\n✓ Published ${tag}`);
console.log('  Note: auto-update reaches users only when the repo is PUBLIC.');
