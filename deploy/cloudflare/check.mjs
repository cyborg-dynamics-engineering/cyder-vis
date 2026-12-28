// Check the isolated artifact before upload, then compare every public byte
// against the same manifest. This script never needs a Cloudflare credential.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { copyFile, readFile, readdir } from 'node:fs/promises';

const origin = 'https://app.cydervis.com/';
const files = ['app.css', 'controls.js', 'cydervis_web.js', 'cydervis_web_bg.wasm',
  'gs-usb.js', 'hosted.js', 'icon.png', 'imu.dbc', 'index.html', 'licences.txt',
  'paint.js', 'vehicle.cydervis', 'vehicle.dbc'];
const [mode, directory] = process.argv.slice(2);
assert(['check','stage','verify'].includes(mode));
const root = directory || 'assets';
const manifest = await readFile(root + '/build.json');
const build = JSON.parse(manifest);
assert.equal(build.commit, process.env.GITHUB_SHA);
assert.equal(build.run, process.env.GITHUB_RUN_ID);
assert.deepEqual(Object.keys(build.files).sort(), files);
async function download(name) {
  const url = origin + (name === 'index.html' ? '' : name);
  const response = await fetch(url, {redirect:'error', signal:AbortSignal.timeout(30000)});
  assert.equal(response.status, 200, url);
  assert.equal(response.headers.get('X-CyderVis-Hosting'), 'static', name);
  assert.equal(response.headers.get('Permissions-Policy'), 'usb=(self)', name);
  return Buffer.from(await response.arrayBuffer());
}
if (mode === 'verify') {
  assert(manifest.equals(await download('build.json')), 'The new release has not propagated yet');
} else {
  const entries = await readdir(root,{withFileTypes:true});
  assert(entries.every(item=>item.isFile()));
  assert.deepEqual(entries.map(item=>item.name).sort(), [...files,'build.json'].sort());
}
await Promise.all(files.map(async name=>{
  const data = mode === 'verify' ? await download(name) : await readFile(root + '/' + name);
  assert(data.length && data.length < 10 * 1024 ** 2, name);
  assert.equal(createHash('sha256').update(data).digest('hex'),build.files[name],name);
}));
if (mode === 'stage') await copyFile('_headers', root + '/_headers');
console.log('Verified ' + files.length + ' app files from ' + build.commit);
