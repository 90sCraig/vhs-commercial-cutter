// Verify and assemble the corresponding-source assets required by this release.
const fs=require('fs'),path=require('path'),crypto=require('crypto'),{execFileSync}=require('child_process');
const root=path.resolve(__dirname,'..');
const hash=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const manifest=JSON.parse(fs.readFileSync(path.join(root,'docs/mpv-runtime-manifest.json'),'utf8'));
const unique=[...new Map(manifest.packages.map(p=>[p.source.file,p.source])).values()];
const sourceDir=path.join(root,'output/msys2/sources');
let groups=[[]],bytes=0;
for(const source of unique){
 const file=path.join(sourceDir,source.file);
 if(!fs.existsSync(file)||hash(file)!==source.sha256)throw new Error(`Missing or altered source: ${source.file}`);
 const size=fs.statSync(file).size;
 if(bytes+size>1500000000){groups.push([]);bytes=0;}
 groups.at(-1).push(source.file);bytes+=size;
}
const assets=[];fs.mkdirSync(path.join(root,'dist'),{recursive:true});
for(const [i,names]of groups.entries()){
 const name=`mpv-sources-0.41.0-beta.2-part${i+1}.tar`,file=path.join(root,'dist',name);
 execFileSync('tar',['-cf',file,'-C',sourceDir,...names],{stdio:'inherit'});
 assets.push({file:name,sha256:hash(file),bytes:fs.statSync(file).size,sources:names});
}
fs.writeFileSync(path.join(root,'docs/mpv-source-assets.json'),JSON.stringify({runtimeManifestSha256:crypto.createHash('sha256').update(JSON.stringify(manifest)).digest('hex'),assets},null,2)+'\n');
console.log(`Verified ${unique.length} source archives, assembled ${assets.length} release assets.`);
