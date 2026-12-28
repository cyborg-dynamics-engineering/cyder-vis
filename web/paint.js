// egui sends premultiplied RGBA vertices in logical points. Keep font and icon
// textures on the GPU between frames, updating just the rectangles that changed.
export function renderer(canvas) {
  const gl = canvas.getContext('webgl2', {alpha: false, antialias: false});
  if (!gl) throw new Error('CyderVis needs a browser with WebGL 2 enabled.');
  const program = gl.createProgram();
  function shader(type, source) {
    const part = gl.createShader(type);
    gl.shaderSource(part, source);
    gl.compileShader(part);
    if (!gl.getShaderParameter(part, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(part));
    gl.attachShader(program, part);
    gl.deleteShader(part);
  }
  shader(gl.VERTEX_SHADER, `#version 300 es
    layout(location=0) in vec2 position;
    layout(location=1) in vec2 uv;
    layout(location=2) in vec4 color;
    uniform vec2 screen;
    out vec2 texCoord;
    out vec4 tint;
    void main() {
      gl_Position = vec4(position / screen * vec2(2.,-2.) + vec2(-1.,1.), 0., 1.);
      texCoord = uv;
      tint = color;
    }`);
  shader(gl.FRAGMENT_SHADER, `#version 300 es
    precision highp float;
    uniform sampler2D atlas;
    in vec2 texCoord;
    in vec4 tint;
    out vec4 pixel;
    void main() { pixel = texture(atlas, texCoord) * tint; }`);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  const screen = gl.getUniformLocation(program, 'screen');
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  gl.enable(gl.SCISSOR_TEST);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 20, 0);
  gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 20, 8);
  gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, 20, 16);
  for (const i of [0,1,2]) gl.enableVertexAttribArray(i);
  const textures = new Map();
  const decoder = new TextDecoder();

  return (buffer, [w,h], scale) => {
    let offset = new DataView(buffer).getUint32(0, true);
    const frame = JSON.parse(decoder.decode(new Uint8Array(buffer, 4, offset-4)));
    function take(length) {
      const data = new Uint8Array(buffer, offset, length);
      offset += length;
      return data;
    }
    const width = Math.round(w*scale), height = Math.round(h*scale);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    gl.viewport(0,0,width,height);
    gl.uniform2f(screen,w,h);
    gl.scissor(0,0,width,height);
    gl.clearColor(0.075,0.098,0.133,1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const {id,pos,size:[tw,th]} of frame.textures) {
      if (!textures.has(id)) textures.set(id,gl.createTexture());
      gl.bindTexture(gl.TEXTURE_2D,textures.get(id));
      const pixels = take(tw*th*4);
      if (pos) {
        gl.texSubImage2D(gl.TEXTURE_2D,0,...pos,tw,th,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
      } else {
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,tw,th,0,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
      }
    }
    for (const mesh of frame.meshes) {
      const [x,y,x2,y2] = mesh.clip.map(v => Math.round(v*scale));
      gl.scissor(x,height-y2,Math.max(0,x2-x),Math.max(0,y2-y));
      gl.bindTexture(gl.TEXTURE_2D,textures.get(mesh.texture));
      gl.bufferData(gl.ARRAY_BUFFER,take(mesh.vertices*20),gl.STREAM_DRAW);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,take(mesh.indices*4),gl.STREAM_DRAW);
      gl.drawElements(gl.TRIANGLES,mesh.indices,gl.UNSIGNED_INT,0);
    }
    for (const id of frame.free) {
      gl.deleteTexture(textures.get(id));
      textures.delete(id);
    }
    return frame;
  };
}
