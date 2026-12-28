// Exercise the exact WASM package destined for Pages, without a browser server.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, Workspace } from '../docs/book/app/cydervis_web.js';

const bytes = name => readFileSync(new URL('../' + name, import.meta.url));
initSync({module: bytes('docs/book/app/cydervis_web_bg.wasm')});
const app = new Workspace();
let tick = 0;
function draw(events = [], workspace = app) {
  const input = {fresh:tick === 0, visible:true, focused:true, size:[1280,720], scale:1, modifiers:0, events};
  const packet = workspace.draw(JSON.stringify(input), tick++ / 60);
  const header = new DataView(packet.buffer).getUint32(0, true);
  const frame = JSON.parse(new TextDecoder().decode(packet.subarray(4,header)));
  assert(frame.meshes.length > 0);
  if (input.fresh) assert(frame.textures.length > 0);
}
draw();
assert.equal(app.status(),'Interface ·  · 0 frames · 0 IDs');
app.demo();
draw();
assert.equal(app.status(),'Dashboard · example · 2888 frames · 8 IDs');
const demo = JSON.parse(app.project());
assert.deepEqual([demo.layout.dashboard,...demo.layout.additional_dashboards].map(o=>o.name),['Vehicle','Power & GPS','Motion']);
assert.deepEqual(bytes('docs/book/app/vehicle.dbc'),bytes('examples/vehicle.dbc'));
assert.deepEqual(bytes('docs/book/app/vehicle.cydervis'),bytes('examples/vehicle.cydervis'));
const snapshot = JSON.parse(bytes('examples/imu-dashboard.cydervis'));
assert.equal(demo.dbc.sha256, JSON.parse(bytes('examples/vehicle.cydervis')).dbc.sha256);
assert.equal(demo.templates.length,0);
assert(demo.layout.dashboard.widgets.length > 2);
function click(workspace, x, y) {
  draw([{move:[x,y]}], workspace);
  draw([{button:[x,y,0,true,0]}], workspace);
  draw([{button:[x,y,0,false,0]}], workspace);
  draw([], workspace);
}
for (const [x,tab] of [[250,'Receive'],[350,'Timing'],[445,'Transmit'],[540,'DBC'],[640,'Trace'],[50,'Interface'],[150,'Dashboard']]) {
  click(app,x,55);
  assert.equal(app.status().split(' · ')[0],tab);
}
const running = app.status();
assert.match(running,/^Dashboard · example · [0-9]+ frames · 8 IDs$/);
assert(Number(running.split(' · ')[2].split(' ')[0])>2888);
assert.equal(app.take_action(),'');
const encode = s => new TextEncoder().encode(s);
assert.throws(()=>app.open('bad.log',encode('(1) can0 800#FF')),/Line 1/);
assert.throws(()=>app.open('short.log',encode('(1) can0 123##1AA00B')),/Line 1/);
assert.equal(app.status(),running);
app.open('test.log',encode('(1) can0 123#5544\n(2) can0 123#R8\n(3) can0 123##1AABB\n(4) can1 123#00 T'));
draw();
assert.equal(app.status(),'Receive · can0 · 3 frames · 1 IDs');
assert.equal(JSON.parse(app.project()).dbc,null);
assert.throws(()=>app.open('test.cydervis',encode(JSON.stringify(demo))),/matching DBC/);
app.open('motion.log',bytes('examples/imu-simulator.log'));
app.open('imu.dbc',bytes('examples/imu.dbc'));
draw();
app.open('test.cydervis',encode(JSON.stringify(snapshot)));
draw();
assert.match(app.status(),/^Dashboard · vcan0 · /);
assert.deepEqual(JSON.parse(app.project()).layout.dashboard.widgets,snapshot.layout.dashboard.widgets);
console.log('Verified all tabs, local CAN log import, DBC matching and dashboard round trip.');

// Real browser workspace, synthetic gs_usb bulk and control transfers.
const { CanUsb, timing } = await import('../docs/book/app/gs-usb.js');
const info = new DataView(new ArrayBuffer(40));
[0,170000000,1,256,1,128,128,1,512,1].forEach((n,i) => info.setUint32(4*i,n,true));
for (const rate of [125000,250000,500000,1000000]) {
  const bt = timing(info,rate);
  const word = i => bt.getUint32(4*i,true);
  assert.equal((1+word(0)+word(1)+word(2))*word(4)*rate,170000000);
}
assert.throws(()=>timing(info,0));
const commands = [], writes = [];
let deliver;
const device = {
  configuration:{configurationValue:1,interfaces:[{interfaceNumber:0,
    alternate:{interfaceClass:255,endpoints:[{type:'bulk',direction:'in',endpointNumber:1},
      {type:'bulk',direction:'out',endpointNumber:2}]}}]},
  async open(){ this.opened = true; },
  async close(){ this.opened = false; },
  async claimInterface(n){ assert.equal(n,0); },
  async releaseInterface(n){ assert.equal(n,0); },
  async controlTransferOut(setup, data) {
    commands.push([setup.request,data.getUint32(0,true)]);
    return {status:'ok',bytesWritten:data.byteLength};
  },
  async controlTransferIn(setup, length) {
    return {status:'ok',data:setup.request===4 ? info : new DataView(new ArrayBuffer(length))};
  },
  transferIn(ep) {
    assert.equal(ep,1);
    return new Promise(resolve => {deliver = data => resolve({status:'ok',data});});
  },
  async transferOut(ep,packet) {
    assert.equal(ep,2);
    const data = new DataView(packet.buffer.slice(0));
    writes.push(data);
    deliver(data);
    return {status:'ok',bytesWritten:data.byteLength};
  },
};
const bus = new CanUsb(device,(...args)=>app.usb_frame(...args),e=>{throw e;});
app.usb_available(true);
await bus.open(500000);
app.usb_connected('SH-C31A');
assert.deepEqual(commands.map(c=>c[0]),[0,2,1,2]);
assert.equal(app.status(),'Receive · usb0 · 0 frames · 0 IDs');
assert.throws(()=>app.open('test.log',encode('(1) can0 321#1234')),/Disconnect USB/);
const rx = new DataView(new ArrayBuffer(20));
rx.setUint32(0,0xffffffff,true);
rx.setUint32(4,0x321,true);
rx.setUint8(8,2);
rx.setUint16(12,0xabcd);
deliver(rx);
await new Promise(setImmediate);
const tx = {id:0x12345,extended:true,data:[255,0],cycle:0};
assert.throws(()=>bus.send(tx),/disabled/);
assert.equal(writes.length,0);
bus.arm();
assert.throws(()=>bus.send({...tx,extended:false}),/CAN ID/);
assert.throws(()=>bus.send({...tx,data:[256]}),/CAN ID/);
bus.send(tx);
await new Promise(setImmediate);
assert.equal(writes[0].getUint32(4,true),0x80012345);
assert.equal(writes[0].getUint8(8),2);
assert.equal(app.status(),'Receive · usb0 · 2 frames · 2 IDs');
app.open('imu.dbc',bytes('examples/imu.dbc'));
draw();
assert.match(app.capture(),/321#ABCD RX\n.*00012345#FF00 TX\n/);
assert.deepEqual(JSON.parse(app.project()).templates,[]);
bus.send({...tx,cycle:10,key:1});
bus.send({...tx,id:0x234,cycle:10,key:2});
await new Promise(resolve=>setTimeout(resolve,35));
bus.cancel(2);
assert(writes.some(frame=>frame.getUint32(4,true)===0x80000234));
const atCancel = writes.length;
await new Promise(resolve=>setTimeout(resolve,60));
bus.stop();
const sent = writes.length;
assert(sent>atCancel);
assert(writes.slice(atCancel).every(frame=>frame.getUint32(4,true)===0x80012345));
await new Promise(resolve=>setTimeout(resolve,40));
assert.equal(writes.length,sent);
assert.throws(()=>bus.send(tx),/disabled/);
await bus.close();
app.usb_closed();
assert.equal(device.opened,false);
assert.deepEqual(commands.at(-1),[2,0]);
assert.throws(()=>app.usb_frame(0x123,0,new Uint8Array(),false,1));
app.open('usb0.log',encode(app.capture()));
assert.equal(app.status(),'Receive · usb0 · '+(sent+1)+' frames · 3 IDs');
console.log('Verified WebUSB timing, capture, DBC, TX interlocks, echoed frames, stop and export.');

// The vehicle owns the input until explicitly stopped, even while paused.
for (const paused of [false,true]) {
  const vehicle = new Workspace();
  vehicle.usb_available(true);
  vehicle.demo();
  draw([],vehicle);
  if (paused) click(vehicle,681,136);
  click(vehicle,50,55);
  const state = paused ? 'paused' : 'running';
  assert.equal(vehicle.status(),`Interface · Demonstration ${state} · USB disabled`);
  click(vehicle,350,384); // Disabled Connect USB
  assert.equal(vehicle.take_action(),'');
  assert.throws(()=>vehicle.usb_connected('SH-C31A'),/Stop demonstration/);
  assert.throws(()=>vehicle.usb_frame(123,0,new Uint8Array(),false,0),/disconnected/);
  click(vehicle,550,260); // Stop demonstration
  assert.equal(vehicle.status(),'Interface ·  · 0 frames · 0 IDs');
  assert.equal(vehicle.take_action(),'');
  assert.deepEqual(JSON.parse(vehicle.project()).layout.dashboard.widgets,demo.layout.dashboard.widgets);
  click(vehicle,350,273); // The picker still needs an explicit click
  assert.equal(vehicle.take_action(),'connect:500000');
  assert.throws(()=>vehicle.demo(),/cancel the connection/);
  vehicle.usb_closed(); // Picker cancelled
  vehicle.demo();
  assert.match(vehicle.status(),/^Dashboard · example/);
  vehicle.free();
}
console.log('Verified running and paused demonstration interlocks, Stop demonstration and USB picker cancellation.');

// Exercise the same egui controls as a pointer user, including the TX lock.
const gui = new Workspace();
gui.usb_connected('SH-C31A');
draw([],gui);
click(gui,445,55);  // Transmit
click(gui,45,138);  // Add new
click(gui,98,213);  // Send is disabled
assert.equal(gui.take_action(),'');
click(gui,110,95);  // Enable TX
assert.equal(gui.take_action(),'arm');
click(gui,98,213);
assert.deepEqual(JSON.parse(gui.take_action()),{key:0,id:0,extended:false,data:[],cycle:0});
click(gui,1220,55); // Stop All TX
assert.equal(gui.take_action(),'stop');
assert.deepEqual(JSON.parse(gui.project()).templates,[]);
gui.usb_closed();
gui.demo();
const split = {tabs:['Receive'],active:'Receive'};
gui.open('split.cydervis',encode(JSON.stringify({...demo,split,panel:260})));
draw([],gui);
assert.deepEqual(JSON.parse(gui.project()).split,split);
gui.edit_dbc('imu.dbc',bytes('examples/imu.dbc'));
assert.match(gui.dbc_source(),/VERSION "0.1"/);
assert.throws(()=>gui.usb_connected('SH-C31A'),/Stop demonstration/);
click(gui,50,55); // Interface in a split workspace
assert.match(gui.status(),/Demonstration running/);
click(gui,270,140); // Stop demonstration
assert.equal(gui.status(),'Interface ·  · 0 frames · 0 IDs');
assert.deepEqual(JSON.parse(gui.project()).split,split);
gui.usb_connected('SH-C31A');
draw([],gui);
assert.equal(gui.status(),'Receive · usb0 · 0 frames · 0 IDs');
assert.equal(JSON.parse(gui.project()).dbc,null);
assert.throws(()=>gui.demo(),/Disconnect USB/);
assert.equal(gui.take_action(),'');
gui.free();
console.log('Verified TX controls, split tabs and DBC editor import and export.');
