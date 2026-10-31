const fs=require('fs'),path=require('path'),crypto=require('crypto');
const root=path.resolve(__dirname,'..');
const hash=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const manifestFile=path.join(root,'docs/mpv-runtime-manifest.json');
const bundle=JSON.parse(fs.readFileSync(path.join(root,'docs/mpv-source-assets.json'),'utf8'));
if(crypto.createHash('sha256').update(JSON.stringify(JSON.parse(fs.readFileSync(manifestFile,'utf8')))).digest('hex')!==bundle.runtimeManifestSha256)throw Error('Source assets do not match the runtime manifest');
const manifest=JSON.parse(fs.readFileSync(manifestFile,'utf8'));
const included=new Set(bundle.assets.flatMap(a=>a.sources));
for(const p of manifest.packages)if(!included.has(p.source.file))throw Error('Source not included: '+p.name);
for(const asset of bundle.assets){const file=path.join(root,'dist',asset.file);if(!fs.existsSync(file)||hash(file)!==asset.sha256)throw Error('Missing/altered source asset: '+asset.file);}
console.log('Runtime source assets verified.');
