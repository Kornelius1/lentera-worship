(function () {
  const started = new Set(); // kamera yang dimulai dari jendela ini
  const timers = new Map(); // nama -> timer penutupan tertunda
  const GRACE_MS = 2000;
  const invoke = (c, a) => window.__TAURI__.core.invoke(c, a);

  const cancel = (name) => {
    clearTimeout(timers.get(name));
    timers.delete(name);
  };

  window.CamSource = {
    async url(name) {
      cancel(name);
      const u = await invoke("cam_start", { name });
      started.add(name);
      return u;
    },
    release(name) {
      cancel(name);
      started.delete(name);
      return invoke("cam_stop", { name }).catch(() => {});
    },
    sync(wanted) {
      for (const n of [...started]) {
        if (wanted.has(n)) {
          cancel(n);
        } else if (!timers.has(n)) {
          timers.set(
            n,
            setTimeout(() => this.release(n), GRACE_MS),
          );
        }
      }
    },
  };

  let ndiSeq = 0;
  const ndiStreams = new Map(); // "sumber|lebar" -> stream bersama

  const paint = (c, bmp) => {
    if (c.dataset.dead === "1") return;
    if (c.tagName !== "CANVAS") {
      console.error("NdiSource.attach butuh <canvas>, dapat:", c.tagName, c);
      return;
    }
    if (c.width !== bmp.width) c.width = bmp.width;
    if (c.height !== bmp.height) c.height = bmp.height;
    c.getContext("2d", { alpha: false }).drawImage(bmp, 0, 0);
  };

  window.NdiSource = {
    // `canvas` harus elemen <canvas>
    attach(canvas, sourceName, { width = 1280 } = {}) {
      const t = window.__TAURI__;
      if (!t || !t.core || !sourceName) return () => {};

      if (canvas.tagName !== "CANVAS") {
        console.error(
          "NdiSource.attach dipanggil dengan",
          canvas.tagName,
          new Error().stack,
        );
        return () => {};
      }

      const key = `${sourceName}|${width}`;
      let s = ndiStreams.get(key);

      if (s) {
        clearTimeout(s.timer);
      } else {
        s = {
          slot: `ndi-${++ndiSeq}`,
          subs: new Set(),
          last: null, // ImageBitmap terakhir
          pending: null, // buffer JPEG terbaru yang belum diproses
          busy: false,
          timer: 0,
        };
        ndiStreams.set(key, s);
        const stream = s;
        const ch = new t.core.Channel();

        // Hanya frame terbaru yang diproses; frame lama yang menumpuk dibuang.
        const pump = async () => {
          if (stream.busy) return;
          stream.busy = true;
          try {
            while (stream.pending) {
              const buf = stream.pending;
              stream.pending = null;
              if (ndiStreams.get(key) !== stream) break;
              let bmp;
              try {
                bmp = await createImageBitmap(
                  new Blob([buf], { type: "image/jpeg" }),
                );
              } catch {
                continue; // frame rusak
              }
              if (ndiStreams.get(key) !== stream) {
                bmp.close();
                break;
              }
              if (stream.last) stream.last.close();
              stream.last = bmp;
              for (const c of stream.subs) paint(c, bmp);
            }
          } finally {
            stream.busy = false;
          }
        };

        ch.onmessage = (buf) => {
          stream.pending = buf;
          pump();
        };

        invoke("ndi_preview_start", {
          name: sourceName,
          width,
          slot: stream.slot,
          onFrame: ch,
        })
          .then(() => {
            if (ndiStreams.get(key) !== stream)
              invoke("ndi_preview_stop", { slot: stream.slot }).catch(() => {});
          })
          .catch((err) => {
            console.warn("Failed to open NDI:", err);
            if (ndiStreams.get(key) === stream) ndiStreams.delete(key);
          });
      }

      s.subs.add(canvas);
      if (s.last) paint(canvas, s.last); // tampilkan frame terakhir langsung

      const stream = s;
      return () => {
        stream.subs.delete(canvas);
        if (stream.subs.size) return;
        stream.timer = setTimeout(() => {
          if (stream.subs.size || ndiStreams.get(key) !== stream) return;
          ndiStreams.delete(key);
          stream.pending = null;
          if (stream.last) {
            stream.last.close();
            stream.last = null;
          }
          invoke("ndi_preview_stop", { slot: stream.slot }).catch(() => {});
        }, 1500);
      };
    },
  };
})();
