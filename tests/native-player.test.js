const { test } = require('node:test');
const assert = require('node:assert/strict');
const { NativePlayer } = require('../renderer/playback');
function setup(){let receive;const calls=[];const api={onPlaybackState:cb=>{receive=cb;},playbackOpen:async(url,id)=>{calls.push(['open',url,id]);},playbackAction:async(id,action,value)=>calls.push([action,value,id])};const p=new NativePlayer({style:{},classList:{},focus(){}},api);return {p,calls,receive:m=>receive(m)};}
test('native player queues restore seeking and playback after opening the source',async()=>{
 const {p,calls}=setup();p.src='file:///C:/tape.mkv';p.currentTime=120;await p.play();
 assert.deepEqual(calls.map(c=>c[0]),['open','seek','play']);assert.equal(calls[1][1],120);
});
test('late native source events cannot overwrite the newly opened tape',async()=>{
 const {p,receive}=setup();p.src='old';const old=p.id;p.src='new';
 receive({id:old,type:'loaded',duration:999,time:44});assert.equal(p.readyState,0);
 receive({id:p.id,type:'loaded',duration:300,time:0,height:1080});assert.equal(p.duration,300);assert.equal(p.videoHeight,1080);
});
test('native time, pause, and EOF events update the shared transport state',()=>{
 const {p,receive}=setup();p.src='tape';let updates=0;p.addEventListener('timeupdate',()=>updates++);
 receive({id:p.id,type:'property',name:'time-pos',value:120.5});
 receive({id:p.id,type:'property',name:'pause',value:false});
 assert.equal(p.currentTime,120.5);assert.equal(p.paused,false);assert.equal(updates,2);
 receive({id:p.id,type:'property',name:'eof-reached',value:true});assert.equal(p.paused,true);
});
