const { test } = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const { PlaybackService } = require('../src/playback/service');
class FakePlayer extends EventEmitter {
  constructor() { super(); this.calls=[]; this.values={'pause':true,'duration':300,'time-pos':0,'eof-reached':false}; }
  async start() {}
  async load(file,start,end) { this.calls.push(['load',file,start,end]);this.values['time-pos']=start;setImmediate(()=>this.emit('event',{event:'file-loaded'})); }
  async pause(p) {this.values.pause=p;this.calls.push(['pause',p]);}
  async get(p) {return this.values[p];}
  async seek(t) {this.values['time-pos']=t;this.calls.push(['seek',t]);setImmediate(()=>this.emit('event',{event:'playback-restart'}));}
  async step(n) {this.calls.push(['step',n]);}
  async close(){this.closed=true;}
  async command(c){this.calls.push(c);}
}
function setup(){const p=new FakePlayer(),events=[];const service=new PlaybackService('fake',e=>events.push(e),()=>p);return {p,events,service};}
test('native review ranges clear when normal timeline seeking resumes',async()=>{
 const {p,service}=setup();await service.open(__filename,'one');
 await service.action('one','range',{start:114,end:126});
 await service.action('one','seek',200);
 assert.deepEqual(p.calls.filter(c=>c[0]==='load').map(c=>c.slice(2)),[[0,null],[114,126],[200,null]]);
 assert.equal(p.values.pause,false);await service.close();
});
test('stale source operations are ignored and stale property events cannot update a newer load',async()=>{
 const {p,events,service}=setup();
 const first=service.open(__filename,'old'),second=service.open(__filename,'new');
 await Promise.all([first,second]);await service.action('old','seek',100);
 assert.equal(p.calls.some(c=>c[0]==='seek'),false);
 assert.equal(events.filter(e=>e.type==='loaded').length,1);
 assert.equal(events.find(e=>e.type==='loaded').id,'new');await service.close();
});
test('a closed native window can be reopened without changing the source path',async()=>{
 const players=[],service=new PlaybackService('fake',()=>{},()=>{const p=new FakePlayer();players.push(p);return p;});
 await service.open(__filename,'one');players[0].failure=new Error('closed');
 await service.open(__filename,'two');assert.equal(players.length,2);assert.equal(service.source,__filename);await service.close();
});
test('native transport rejects unsupported actions and invalid review boundaries',async()=>{
 const {service}=setup();await service.open(__filename,'one');
 await assert.rejects(service.action('one','range',{start:30,end:10}),/Invalid/);
 await assert.rejects(service.action('one','seek',NaN),/Invalid/);
 await assert.rejects(service.action('one','raw-command',['quit']),/Unsupported/);
 await service.close();
});
const { previewFilters } = require('../src/playback/effects');
test('live filters use export ordering and reject injected or invalid values', () => {
 const color={enabled:true,brightness:.1,contrast:1.1,saturation:1.2,gamma:1,r:.1,g:0,b:0};
 const filters=previewFilters({enabled:true,color,enhance:'sp'});
 assert.match(filters[0].params.graph,/hqdn3d=.*eq=.*colorbalance=.*unsharp=/);
 assert.deepEqual(previewFilters({enabled:false}),[]);
 assert.throws(()=>previewFilters({enabled:true,color:{...color,brightness:'0,evil'},enhance:'sp'}),/Invalid/);
 assert.throws(()=>previewFilters({enabled:true,color,enhance:'custom'}),/Invalid/);
});
test('live effects clear for original comparison and do not accept stale source requests',async()=>{
 const {p,service}=setup();await service.open(__filename,'one');
 const color={enabled:true,brightness:.1,contrast:1,saturation:1,gamma:1,r:0,g:0,b:0};
 await service.action('one','effects',{enabled:true,color,enhance:'off'});
 assert.ok(p.calls.some(c=>c[1]==='vf' && c[2][0]?.name==='lavfi'));
 await service.action('one','effects',{enabled:false});
 assert.deepEqual(p.calls.at(-2),['set_property','vf',[]]);
 assert.deepEqual(p.calls.at(-1),['set_property','hwdec','auto-safe']);
 const count=p.calls.length; await service.action('old','effects',{enabled:true,color,enhance:'sp'});
 assert.equal(p.calls.length,count);await service.close();
});
test('opening a rendered sample clears live filters before loading to avoid double correction',async()=>{
 const {p,service}=setup();await service.open(__filename,'original');
 await service.action('original','effects',{enabled:true,enhance:'sp',color:{enabled:false,brightness:0,contrast:1,saturation:1,gamma:1,r:0,g:0,b:0}});
 p.calls=[];await service.open(__filename,'sample');
 assert.deepEqual(p.calls[0],['set_property','vf',[]]);
 assert.equal(p.calls[2][0],'load');await service.close();
});
