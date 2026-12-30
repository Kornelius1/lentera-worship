const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);

const W = 1920;
const H = 1080;
const FRAME_BYTES = W * H * 2;
const FPS = 30;
const SECONDS = 10;

const VERT = `
attribute vec2 p;
varying vec2 uv;
void main() {
  uv = vec2((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
  gl_Position = vec4(p, 0.0, 1.0);
}`;

const FRAG = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 uv;
uniform sampler2D tex;
uniform float width;
void main() {
  vec4 t = texture2D(tex, uv);
  float odd = mod(floor(uv.x * width), 2.0);
  float yy = odd > 0.5 ? t.a : t.g;
  float y = (yy - 0.0627451) * 1.164384;
  float u = (t.r - 0.5019608) * 1.138393;
  float v = (t.b - 0.5019608) * 1.138393;
  gl_FragColor = vec4(y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u, 1.0);
}`;

function createRenderer() {
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const gl = canvas.getContext("webgl", { alpha: false, antialias: false });
  if (!gl) return null;

  const compile = (type, src) => {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    return s;
  };

  const prog = gl.createProgram();
  gl.attachShader(prog, compile(gl.VERTEX_SHADER, VERT));
  gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, FRAG));
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return null;
  gl.useProgram(prog);

  const vbo = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.bufferData(
    gl.ARRAY_BUFFER,
    new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]),
    gl.STATIC_DRAW,
  );
  const loc = gl.getAttribLocation(prog, "p");
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.uniform1i(gl.getUniformLocation(prog, "tex"), 0);
  gl.uniform1f(gl.getUniformLocation(prog, "width"), W);
  gl.viewport(0, 0, W, H);

  const px = new Uint8Array(4);

  return {
    draw(bytes) {
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA,
        W / 2,
        H,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        bytes,
      );
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
    },
    dispose() {
      const ext = gl.getExtension("WEBGL_lose_context");
      if (ext) ext.loseContext();
    },
  };
}

const f1 = (x) => String(+Number(x).toFixed(1));

function verdict(lostPct, upAvg, latAvg) {
  const budget = 1000 / FPS;
  if (lostPct > 5 || upAvg > budget * 0.8)
    return "Not viable on this machine: frames are lost or the upload is too slow.";
  if (lostPct > 0 || upAvg > budget * 0.4 || latAvg > 100)
    return "Borderline: it works, but there is little headroom.";
  return "Viable: frames arrive complete and the upload is cheap. Compare CPU in Task Manager with the JPEG path.";
}

async function run(out, btn) {
  const renderer = createRenderer();
  if (!renderer) {
    out.textContent = "WebGL is not available in this webview.";
    return;
  }

  btn.disabled = true;
  out.textContent = `Running for ${SECONDS} seconds at ${FPS} fps. Watch CPU in Task Manager now.`;

  let received = 0;
  let upSum = 0;
  let upMax = 0;
  let latSum = 0;
  let latMax = 0;

  const ch = new window.__TAURI__.core.Channel();
  ch.onmessage = (data) => {
    const bytes = new Uint8Array(data);
    if (bytes.length !== FRAME_BYTES) return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, 16);
    const sentMs = Number(view.getBigUint64(8, true));
    const lat = Math.max(0, Date.now() - sentMs);

    const t0 = performance.now();
    renderer.draw(bytes);
    const up = performance.now() - t0;

    received += 1;
    upSum += up;
    upMax = Math.max(upMax, up);
    latSum += lat;
    latMax = Math.max(latMax, lat);
  };

  try {
    const res = await invoke("ipc_bench", {
      frameBytes: FRAME_BYTES,
      fps: FPS,
      seconds: SECONDS,
      onFrame: ch,
    });
    await new Promise((r) => setTimeout(r, 600));

    const n = Math.max(received, 1);
    const upAvg = upSum / n;
    const latAvg = latSum / n;
    const lost = Math.max(0, res.sent - received);
    const lostPct = res.sent ? (lost / res.sent) * 100 : 0;

    out.textContent = [
      `Sent ${res.sent} frames of ${f1(FRAME_BYTES / 1048576)} MB in ${f1(res.seconds)} s (send call avg ${f1(res.sendAvgMs)} ms, max ${f1(res.sendMaxMs)} ms)`,
      `Received ${received} frames, lost ${lost} (${f1(lostPct)}%), about ${f1(received / res.seconds)} fps`,
      `Upload and draw avg ${f1(upAvg)} ms, max ${f1(upMax)} ms (budget ${f1(1000 / FPS)} ms)`,
      `Delivery delay avg ${f1(latAvg)} ms, max ${f1(latMax)} ms`,
      verdict(lostPct, upAvg, latAvg),
    ].join("\n");
  } catch (err) {
    out.textContent = `ipc_bench failed: ${err}`;
  } finally {
    renderer.dispose();
    btn.disabled = false;
  }
}

export function buildIpcBench() {
  const wrap = document.createElement("div");

  const note = document.createElement("small");
  note.className = "muted";
  note.textContent =
    "Experimental: tests whether raw 1080p frames can reach the screen without JPEG.";

  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "cf-btn";
  btn.textContent = `Run raw frame test (${SECONDS} s)`;

  const out = document.createElement("div");
  out.className = "muted";
  out.style.whiteSpace = "pre-line";

  btn.addEventListener("click", () => run(out, btn));
  wrap.append(note, btn, out);
  return wrap;
}