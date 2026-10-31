const $ = id => document.getElementById(id);
const fmt = s => { s=Math.max(0,Number(s)||0);const h=Math.floor(s/3600),m=Math.floor(s%3600/60),sec=String(Math.floor(s%60)).padStart(2,'0');return h?`${h}:${String(m).padStart(2,'0')}:${sec}`:`${m}:${sec}`; };
let tape = null;
async function action(name, value) {
  try { const result=await window.review.action(name,value); if(name==='edge') $('status').textContent=`Reviewing ${fmt(result.start)}–${fmt(result.end)}`; }
  catch(e){$('status').textContent=e.message;}
}
function loaded(data) {
  if(!data)return;
  tape=data;$('file').textContent=data.source;
  $('breaks').replaceChildren();
  data.segments.forEach((s,i)=>{const o=document.createElement('option');o.value=i;o.textContent=`${i+1}. ${fmt(s.start)}–${fmt(s.end)} · ${s.reviewStatus||'saved'}`;$('breaks').appendChild(o);});
  for(const id of ['toggle','back','forward','seek'])$(id).disabled=false;
  for(const id of ['start','end','breaks'])$(id).disabled=!data.segments.length;
  $('status').textContent=data.notice||`${data.segments.length} saved breaks loaded. Edits are read-only here.`;
}
$('open').onclick=async()=>{try{loaded(await window.review.open());}catch(e){$('status').textContent=e.message;}};
$('toggle').onclick=()=>action('toggle');
$('back').onclick=()=>action('step',-1);$('forward').onclick=()=>action('step',1);
$('seek').onclick=()=>{const parts=$('position').value.trim().split(':').map(Number);if(!parts.length||parts.length>3||parts.some(n=>!Number.isFinite(n)||n<0)){ $('status').textContent='Enter a valid time.';return;} action('seek',parts.reduce((n,p)=>n*60+p,0));};
for(const side of ['start','end'])$(side).onclick=()=>action('edge',{index:Number($('breaks').value),side});
window.review.onState(s=>{$('time').textContent=`${fmt(s['time-pos'])} / ${fmt(s.duration)}`;$('details').textContent=`Decoder: ${s['hwdec-current']||'software / loading'} · ${s.seeking?'Seeking…':s.pause?'Paused':'Playing'}${s['eof-reached']?' · End of review range':''}`;if(s.notice)$('status').textContent=s.notice;});
window.review.initial().then(loaded).catch(e=>{$('status').textContent=e.message;});
