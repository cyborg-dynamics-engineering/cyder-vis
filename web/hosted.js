import { controls } from './controls.js';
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
  const queue = [];
  let fresh = true, scheduled = false, failed = false, timer;
  const input = controls(canvas, queue, wake);

  async function open(files) {
    const order = f => /\.dbc$/i.test(f.name) ? 1 : /\.cydervis$/i.test(f.name) ? 2 : 0;
    try {
      if (files.length > 3 || new Set(files.map(order)).size !== files.length)
        throw Error('Choose one candump log, one DBC and one dashboard at most.');
      for (const file of files.sort((a,b) => order(a)-order(b))) {
        if (file.size > 16 * 1024 * 1024) throw Error('Use the local app for files over 16 MiB.');
        app.open(file.name, new Uint8Array(await file.arrayBuffer()));
      }
    } catch (e) { app.error(String(e)); }
    canvas.focus();
    wake();
  }
  picker.onchange = () => open([...picker.files]);
  window.ondragover = e => e.preventDefault();
  window.ondrop = e => { e.preventDefault(); open([...e.dataTransfer.files]); };
  document.onvisibilitychange = () => { queue.length = 0; wake(); };
  canvas.onwebglcontextlost = () => { failed = true; show('Graphics connection lost. Reload to reconnect.'); };

  function action(type) {
    if (type === 'open' || type === 'dbc') {
      picker.value = '';
      picker.accept = type === 'dbc' ? '.dbc' : '.log,.txt,.candump,.dbc,.cydervis';
      picker.click();
    } else if (type === 'save') {
      const link = document.createElement('a');
      link.href = URL.createObjectURL(new Blob([app.project()], {type:'application/json'}));
      link.download = 'dashboard.cydervis';
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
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
    if (failed) return;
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
      action(app.take_action());
      if (frame.copy != null) navigator.clipboard.writeText(frame.copy).catch(() => app.error('Clipboard access denied.'));
      if (frame.link) window.open(frame.link,'_blank','noopener,noreferrer');
      if (queue.length || frame.delay <= 16) wake();
      else timer = setTimeout(wake,frame.delay);
    } catch (e) {
      failed = true;
      show('Could not draw CyderVis. ' + e);
    }
  }
  canvas.focus();
  wake();
}
start().catch(e => show('Could not open CyderVis. ' + e));
