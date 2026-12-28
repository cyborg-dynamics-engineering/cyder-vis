import { controls } from './controls.js';
import { renderer } from './paint.js';

const canvas = document.querySelector('canvas');
const status = document.querySelector('[role=status]');
let watch;
const authError = 'Open the private link printed by the running cydervis web command.';
const key = location.hash.slice(1) || sessionStorage.getItem('cydervis');
if (location.hash) {
  history.replaceState(null, '', '/');
  sessionStorage.setItem('cydervis', key);
}

function show(message) {
  status.textContent = message;
  status.hidden = false;
}

async function run() {
  if (!key) throw new Error(authError);
  const paint = renderer(canvas);
  const queue = [];
  let fresh = true, interrupted = false, timer, wake;
  const inputState = controls(canvas, queue, () => wake?.());
  const { zoom } = inputState;
  // Keep a connection open even while background timers are throttled.
  // Closing the page drops this request and disarms TX on the host.
  function watchTx() {
    watch = new AbortController();
    const {signal} = watch;
    fetch('/watch-tx', {method:'POST', headers:{'X-CyderVis':key}, signal})
      .catch(() => {}).finally(() => {
        if (!signal.aborted) {
          interrupted = true;
          watch.abort();
          wake?.();
        }
      });
  }
  watchTx();
  function stopTx() {
    interrupted = true;
    queue.length = 0;
    watch.abort();
  }
  window.onpagehide = stopTx;
  document.onvisibilitychange = () => {
    if (document.hidden) queue.length = 0;
    wake?.();
  };
  let graphicsLost = false;
  canvas.onwebglcontextlost = () => {
    stopTx();
    graphicsLost = true;
    wake?.();
  };
  canvas.focus();

  // One request at a time preserves the order of texture deltas and input.
  // Pointer and keyboard events interrupt egui's idle repaint interval.
  for (;;) {
    if (graphicsLost) throw new Error('Graphics connection lost. Reload to reconnect.');
    const size = [canvas.clientWidth, canvas.clientHeight].map(v => Math.min(8192,Math.round(v*zoom())));
    const scale = Math.max(.5, Math.min(3, devicePixelRatio / zoom()));
    const events = inputState.events();
    const visible = !document.hidden && !interrupted;
    if (visible && watch.signal.aborted) watchTx();
    interrupted = false;
    const input = {fresh, visible, size, scale, focused:document.hasFocus(), modifiers:inputState.modifiers, events};
    const waiting = setTimeout(() => {
      show('Waiting for CyderVis… Check for a file dialog on this computer.');
    },1500);
    let response;
    try {
      response = await fetch('/frame', {
        method:'POST', headers:{'X-CyderVis':key,'Content-Type':'application/json'},body:JSON.stringify(input)
      });
    } finally {
      clearTimeout(waiting);
    }
    if (response.status === 403) throw new Error(authError);
    if (!response.ok) throw new Error('CyderVis could not draw this frame. Reload to reconnect.');
    const frame = paint(await response.arrayBuffer(),size,scale);
    if (interrupted) queue.length = 0;
    fresh = false;
    canvas.style.cursor = frame.cursor;
    status.hidden = true;
    if (frame.copy != null) navigator.clipboard.writeText(frame.copy).catch(() => show('Clipboard access denied.'));
    if (frame.link) window.open(frame.link,'_blank','noopener,noreferrer');
    await new Promise(resolve => {
      wake = () => { clearTimeout(timer); wake = null; resolve(); };
      timer = setTimeout(wake, interrupted || graphicsLost ? 0 : document.hidden ? 1000 : queue.length ? 0 : Math.max(12,frame.delay));
    });
  }
}

// Keep one input stream per server. A reload reconstructs the texture cache.
navigator.locks.request('cydervis', {ifAvailable:true}, async lock => {
  if (!lock) return show('This CyderVis session is open in another tab. Close it and reload here.');
  try { await run(); } catch (err) { show(err.message); } finally { watch?.abort(); }
});
