// Pointer positions and keyboard events use the same units in both builds.
export function controls(canvas, queue, wake) {
  let modifiers = 0;
  const modifierBits = e => (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) |
    (e.shiftKey ? 4 : 0) | (e.metaKey ? 8 : 0);
  const zoom = () => Math.max(1,760 / Math.max(1,canvas.clientWidth),560 / Math.max(1,canvas.clientHeight));

  function push(event) {
    if (event.move && queue.at(-1)?.move) queue.pop();
    queue.push(event);
    wake();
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
  // An embedded browser pane can resize without a window resize event.
  new ResizeObserver(() => wake()).observe(canvas);
  window.onresize = () => wake();
  return {
    zoom,
    get modifiers() { return modifiers; },
    events() {
      // Let egui act on each click before a second click changes focus.
      const release = queue.findIndex(e => e.button && !e.button[3]);
      return queue.splice(0, release < 0 ? 256 : Math.min(256, release + 1));
    }
  };
}
