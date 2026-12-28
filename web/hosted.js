import { controls } from './controls.js';
import { CanUsb, filters } from './gs-usb.js';
import { renderer } from './paint.js';

const canvas = document.querySelector('canvas');
const status = document.querySelector('[role=status]');
const picker = document.querySelector('input');
const show = message => { status.hidden = false; status.textContent = message; };

async function start() {
  const { default: init, Workspace } = await import('./cydervis_web.js');
  await init();
  const paint = renderer(canvas);
  const app = new Workspace();
  const icon = new Image();
  icon.src = './icon.png';
  await icon.decode();
  const surface = document.createElement('canvas');
  surface.width = surface.height = 128;
  const pixels = surface.getContext('2d');
  pixels.drawImage(icon,0,0,128,128);
  app.set_icon(pixels.getImageData(0,0,128,128).data);
  if (new URLSearchParams(location.search).has('demo')) app.demo();
  const queue = [];
  let fresh = true, scheduled = false, failed = false, timer;
  const input = controls(canvas, queue, wake);

  let bus, generation = 0;
  app.usb_available(window.top === window && Boolean(navigator.usb));
  function disconnect(reason) {
    ++generation;
    const current = bus;
    bus = undefined;
    current?.close();
    app.usb_closed();
    if (reason) app.error(String(reason));
    wake();
  }
  async function connect(rate) {
    const session = ++generation;
    let adapter;
    try {
      const device = await navigator.usb.requestDevice({filters});
      if (session !== generation) return;
      adapter = new CanUsb(device, (...args) => {
        if (bus === adapter) {
          app.usb_frame(...args);
          wake();
        }
      }, error => { if (bus === adapter) disconnect(error); });
      await adapter.open(rate);
      if (session !== generation) return adapter.close();
      bus = adapter;
      const name = device.productName || 'gs_usb';
      app.usb_connected(device.serialNumber ? name + ' · ' + device.serialNumber : name);
    } catch (e) {
      await adapter?.close();
      if (session !== generation) return;
      disconnect(e.name === 'NotFoundError' ? 'No USB adapter selected.' :
        'Cannot connect. Check USB permissions and release the adapter from other drivers. ' + e);
    }
    wake();
  }
  navigator.usb?.addEventListener('disconnect',e => {
    if (e.device === bus?.device) disconnect('Adapter unplugged. TX stopped.');
  });
  window.addEventListener('pagehide',() => disconnect());
  document.addEventListener('freeze',() => disconnect('Tab suspended. Reconnect to continue.'));
  async function open(files, editor = false) {
    const order = f => /\.dbc$/i.test(f.name) ? 1 : /\.cydervis$/i.test(f.name) ? 2 : 0;
    try {
      if (files.length > 3 || new Set(files.map(order)).size !== files.length)
        throw Error('Choose one candump log, one DBC and one dashboard at most.');
      for (const file of files.sort((a,b) => order(a)-order(b))) {
        if (file.size > 16 * 1024 * 1024) throw Error('Use the local app for files over 16 MiB.');
        const bytes = new Uint8Array(await file.arrayBuffer());
        if (editor) app.edit_dbc(file.name, bytes);
        else app.open(file.name, bytes);
      }
    } catch (e) { app.error(String(e)); }
    canvas.focus();
    wake();
  }
  picker.onchange = () => open([...picker.files], picker.dataset.mode === 'edit-dbc');
  window.ondragover = e => e.preventDefault();
  window.ondrop = e => { e.preventDefault(); open([...e.dataTransfer.files]); };
  document.onvisibilitychange = () => { queue.length = 0; wake(); };
  canvas.onwebglcontextlost = () => { failed = true; disconnect(); show('Graphics connection lost. Reload to reconnect.'); };

  function action(type) {
    if (['open','dbc','project','edit-dbc'].includes(type)) {
      picker.dataset.mode = type;
      picker.multiple = type === 'open';
      picker.value = '';
      picker.accept = type === 'open' ? '.log,.txt,.candump,.dbc,.cydervis' : type === 'project' ? '.cydervis' : '.dbc';
      picker.click();
    } else if (['save','capture','save-dbc'].includes(type)) {
      const dbc = type === 'save-dbc';
      const capture = type === 'capture';
      const link = document.createElement('a');
      link.href = URL.createObjectURL(new Blob([capture ? app.capture() : dbc ? app.dbc_source() : app.project()], {type:capture || dbc ?'text/plain':'application/json'}));
      link.download = capture ? 'usb0.log' : dbc ? 'database.dbc' : 'dashboard.cydervis';
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
    } else if (type.startsWith('connect:')) {
      connect(Number(type.slice(8)));
    } else if (type === 'disconnect') {
      disconnect();
    } else if (bus && type) {
      try {
        if (type === 'arm') bus.arm();
        else if (type === 'stop') bus.stop();
        else if (type.startsWith('cancel:')) bus.cancel(Number(type.slice(7)));
        else if (type.startsWith('{')) bus.send(JSON.parse(type));
      } catch (error) { disconnect(error); }
    }
  }

  function wake() {
    clearTimeout(timer);
    if (!scheduled && !failed) {
      scheduled = true;
      requestAnimationFrame(draw);
    }
  }
  function draw(now) {
    scheduled = false;
    if (failed || !canvas.clientWidth || !canvas.clientHeight) return;
    try {
      const zoom = input.zoom();
      const size = [canvas.clientWidth,canvas.clientHeight].map(v => Math.min(8192,Math.round(v*zoom)));
      const scale = Math.max(.5,Math.min(3,devicePixelRatio/zoom));
      const data = {fresh,visible:!document.hidden,focused:document.hasFocus(),scale,size,
        modifiers:input.modifiers,events:input.events()};
      const frame = paint(app.draw(JSON.stringify(data),now/1000).buffer,size,scale);
      fresh = false;
      status.hidden = true;
      canvas.style.cursor = frame.cursor;
      canvas.setAttribute('aria-label','CyderVis · ' + app.status());
      for (let next = app.take_action(); next; next = app.take_action()) action(next);
      if (frame.copy != null) navigator.clipboard.writeText(frame.copy).catch(() => app.error('Clipboard access denied.'));
      if (frame.link) window.open(frame.link,'_blank','noopener,noreferrer');
      if (queue.length || frame.delay <= 16) wake();
      else timer = setTimeout(wake,frame.delay);
    } catch (e) {
      failed = true;
      disconnect();
      show('Could not draw CyderVis. ' + e);
    }
  }
  canvas.focus();
  wake();
}
start().catch(e => show('Could not open CyderVis. ' + e));
