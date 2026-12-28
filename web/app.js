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
  let fresh = true, interrupted = false, modifiers = 0, timer, wake;
  const modifierBits = e => (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) |
    (e.shiftKey ? 4 : 0) | (e.metaKey ? 8 : 0);
  const zoom = () => Math.max(1,760 / canvas.clientWidth,560 / canvas.clientHeight);

  function push(event) {
    if (event.move && queue.at(-1)?.move) queue.pop();
    queue.push(event);
    wake?.();
  }
  function pointer(e) {
    modifiers = modifierBits(e);
    return [e.clientX*zoom(), e.clientY*zoom()];
  }
  canvas.onpointermove = e => push({move:pointer(e)});
  canvas.onpointerleave = () => push('leave');
  canvas.onpointerdown = e => {
    canvas.focus();
    canvas.setPointerCapture(e.pointerId);
    const point = pointer(e);
    push({move:point});
    push({button:[...point,e.button,true,modifiers]});
  };
  canvas.onpointerup = e => push({button:[...pointer(e),e.button,false,modifiers]});
  canvas.onpointercancel = () => push('leave');
  canvas.oncontextmenu = e => e.preventDefault();
  canvas.onwheel = e => {
    e.preventDefault();
    const unit = [zoom(),18,canvas.clientHeight][e.deltaMode];
    push({move:pointer(e)});
    push({wheel:[e.deltaX*unit,e.deltaY*unit,modifiers]});
  };
  window.onkeydown = window.onkeyup = e => {
    modifiers = modifierBits(e);
    const down = e.type === 'keydown';
    const shortcut = e.ctrlKey || e.metaKey;
    if (shortcut && ['c','v','x','r','t','w','l','+','=','-','0'].includes(e.key.toLowerCase())) return;
    if (!e.isComposing && !e.altKey && !/^F\d+$/.test(e.key)) e.preventDefault();
    push({key:[e.key,down,e.repeat,modifiers]});
    if (down && !e.isComposing && !shortcut && [...e.key].length === 1) push({text:e.key});
  };
  window.oncompositionend = e => push({text:e.data});
  window.oncopy = e => { e.preventDefault(); push('copy'); };
  window.oncut = e => { e.preventDefault(); push('cut'); };
  window.onpaste = e => {
    e.preventDefault();
    push({paste:e.clipboardData.getData('text/plain').slice(0,65536)});
  };
  window.onblur = () => { modifiers = 0; push('leave'); push({focus:false}); };
  window.onfocus = () => push({focus:true});
  window.onresize = () => wake?.();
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
    // Give egui a chance to act on each click before a second click changes focus.
    const release = queue.findIndex(e => e.button && !e.button[3]);
    const events = queue.splice(0, release < 0 ? 256 : Math.min(256, release + 1));
    const visible = !document.hidden && !interrupted;
    if (visible && watch.signal.aborted) watchTx();
    interrupted = false;
    const input = {fresh, visible, size, scale, focused:document.hasFocus(), modifiers, events};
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
