// Exercise the exact WASM package destined for Pages, without a browser server.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, Workspace } from '../docs/book/app/cydervis_web.js';

const bytes = name => readFileSync(new URL('../' + name, import.meta.url));
initSync({module: bytes('docs/book/app/cydervis_web_bg.wasm')});
const app = new Workspace();
let tick = 0;
function draw(events = []) {
  const input = {fresh:tick === 0, visible:true, focused:true, size:[1280,720], scale:1, modifiers:0, events};
  const packet = app.draw(JSON.stringify(input), tick++ / 60);
  const header = new DataView(packet.buffer).getUint32(0, true);
  const frame = JSON.parse(new TextDecoder().decode(packet.subarray(4,header)));
  assert(frame.meshes.length > 0);
  if (input.fresh) assert(frame.textures.length > 0);
}
draw();
assert.equal(app.status(),'Dashboard · example · 1803 frames · 3 IDs');
const demo = JSON.parse(app.project());
assert.equal(demo.dbc.sha256, JSON.parse(bytes('examples/imu-dashboard.cydervis')).dbc.sha256);
assert.equal(demo.templates.length,0);
assert(demo.layout.dashboard.widgets.length > 2);
for (const [x,tab] of [[250,'Receive'],[350,'Timing'],[445,'Transmit'],[540,'DBC'],[640,'Trace'],[50,'Interface'],[150,'Dashboard']]) {
  draw([{move:[x,55]}]);
  draw([{button:[x,55,0,true,0]}]);
  draw([{button:[x,55,0,false,0]}]);
  draw();
  assert.equal(app.status().split(' · ')[0],tab);
}
const encode = s => new TextEncoder().encode(s);
assert.throws(()=>app.open('bad.log',encode('(1) can0 800#FF')),/Line 1/);
assert.throws(()=>app.open('short.log',encode('(1) can0 123##1AA00B')),/Line 1/);
assert.equal(app.status(),'Dashboard · example · 1803 frames · 3 IDs');
app.open('test.log',encode('(1) can0 123#5544\n(2) can0 123#R8\n(3) can0 123##1AABB\n(4) can1 123#00 T'));
draw();
assert.equal(app.status(),'Receive · can0 · 3 frames · 1 IDs');
assert.equal(JSON.parse(app.project()).dbc,null);
assert.throws(()=>app.open('test.cydervis',encode(JSON.stringify(demo))),/matching DBC/);
app.open('motion.log',bytes('examples/imu-simulator.log'));
app.open('imu.dbc',bytes('examples/imu.dbc'));
draw();
app.open('test.cydervis',encode(JSON.stringify(demo)));
draw();
assert.match(app.status(),/^Dashboard · vcan0 · /);
assert.deepEqual(JSON.parse(app.project()).layout,demo.layout);
console.log('Verified all tabs, local CAN log import, DBC matching and dashboard round trip.');
