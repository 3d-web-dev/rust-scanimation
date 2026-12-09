// Scanimate Model RS-73 — Browser Controller & Rust/WASM Bridge

const WASM_URL = "./scanimate_wasm.wasm";
const TOTAL_PARAMS = 57;

class ScanimateApp {
  constructor() {
    this.wasm = null;
    this.handle = 0;
    this.width = 640;
    this.height = 480;
    this.playing = true;
    this.lastTs = 0;
    this.fpsAccum = 0;
    this.fpsFrames = 0;
    this.fpsDisplay = 60;
    this.gifFrozen = false;
    this.mediaRecorder = null;
    this.recordedChunks = [];
    this.toastTimer = null;

    this.canvas = document.getElementById("crtCanvas");
    this.ctx = this.canvas.getContext("2d", { alpha: false });
    this.telemetryEl = document.getElementById("telemetry");
    this.powerLed = document.getElementById("powerLed");
    this.toastEl = document.getElementById("statusToast");

    this.sliders = new Map();
    this.selects = new Map();
    this.checkboxes = new Map();
    this.bandInputs = new Map();
  }

  async init() {
    this.buildSliderControls();
    this.bindUI();

    try {
      const response = await fetch(WASM_URL);
      if (!response.ok) {
        throw new Error(`HTTP ${response.status} loading ${WASM_URL}`);
      }
      let result;
      if (WebAssembly.instantiateStreaming) {
        try {
          result = await WebAssembly.instantiateStreaming(response.clone(), {});
        } catch {
          const bytes = await response.arrayBuffer();
          result = await WebAssembly.instantiate(bytes, {});
        }
      } else {
        const bytes = await response.arrayBuffer();
        result = await WebAssembly.instantiate(bytes, {});
      }
      this.wasm = result.instance.exports;
      this.handle = this.wasm.engine_create(this.width, this.height);
      this.powerLed.classList.add("online");

      this.syncControlsFromWasm();
      this.updateGifTransportUI();
      this.renderOnce(0);
      this.showToast("SCANIMATE WASM ENGINE ONLINE");

      this.lastTs = performance.now();
      requestAnimationFrame((ts) => this.loop(ts));
    } catch (err) {
      console.error(err);
      this.telemetryEl.textContent = `WASM load error: ${err.message}`;
      this.showToast("Failed to load WASM module", 5000);
    }
  }

  buildSliderControls() {
    document.querySelectorAll(".ctrl[data-param]").forEach((container) => {
      const id = Number(container.dataset.param);
      const label = container.dataset.label;
      const min = container.dataset.min;
      const max = container.dataset.max;
      const step = container.dataset.step;

      const head = document.createElement("div");
      head.className = "ctrl-head";
      const lbl = document.createElement("span");
      lbl.className = "ctrl-label";
      lbl.textContent = label;
      const val = document.createElement("span");
      val.className = "ctrl-val";
      val.textContent = "0";
      head.append(lbl, val);

      const input = document.createElement("input");
      input.type = "range";
      input.min = min;
      input.max = max;
      input.step = step;
      input.addEventListener("input", () => {
        const num = parseFloat(input.value);
        val.textContent = this.formatValue(num, step);
        if (this.wasm && this.handle) {
          this.wasm.engine_set_param(this.handle, id, num);
          if (!this.playing) this.renderOnce(0);
        }
      });

      container.append(head, input);
      this.sliders.set(id, { input, val, step });
    });

    document.querySelectorAll("select[data-param-select]").forEach((sel) => {
      const id = Number(sel.dataset.paramSelect);
      sel.addEventListener("change", () => {
        const num = parseFloat(sel.value);
        if (this.wasm && this.handle) {
          this.wasm.engine_set_param(this.handle, id, num);
          if (id === 0) {
            const mirror = document.getElementById("ruttModeMirror");
            if (mirror) mirror.value = sel.value;
          }
          if (!this.playing) this.renderOnce(0);
        }
      });
      this.selects.set(id, sel);
    });

    const ruttMirror = document.getElementById("ruttModeMirror");
    if (ruttMirror) {
      ruttMirror.addEventListener("change", () => {
        const primary = this.selects.get(0);
        if (primary) primary.value = ruttMirror.value;
        if (this.wasm && this.handle) {
          this.wasm.engine_set_param(this.handle, 0, parseFloat(ruttMirror.value));
          if (!this.playing) this.renderOnce(0);
        }
      });
    }

    document.querySelectorAll("input[data-param-bool]").forEach((cb) => {
      const id = Number(cb.dataset.paramBool);
      cb.addEventListener("change", () => {
        if (this.wasm && this.handle) {
          this.wasm.engine_set_param(this.handle, id, cb.checked ? 1.0 : 0.0);
          if (!this.playing) this.renderOnce(0);
        }
      });
      this.checkboxes.set(id, cb);
    });

    document.querySelectorAll("input[data-band]").forEach((inp) => {
      const idx = Number(inp.dataset.band);
      inp.addEventListener("input", () => {
        const [r, g, b] = this.hexToRgb(inp.value);
        if (this.wasm && this.handle) {
          this.wasm.engine_set_band_rgb(this.handle, idx, r, g, b);
          // Switch colorizer bank to Custom (6) automatically when tweaking custom bands
          this.wasm.engine_set_param(this.handle, 48, 6);
          const colSel = this.selects.get(48);
          if (colSel) colSel.value = "6";
          if (!this.playing) this.renderOnce(0);
        }
      });
      this.bandInputs.set(idx, inp);
    });
  }

  bindUI() {
    // Rack tabs
    document.querySelectorAll(".rack-tab").forEach((tab) => {
      tab.addEventListener("click", () => {
        const target = tab.dataset.tab;
        document.querySelectorAll(".rack-tab").forEach((t) => t.classList.toggle("active", t === tab));
        document.querySelectorAll(".rack-panel").forEach((p) =>
          p.classList.toggle("active", p.dataset.panel === target)
        );
      });
    });

    // Presets
    document.querySelectorAll(".preset-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        if (!this.wasm || !this.handle) return;
        const id = Number(btn.dataset.preset);
        this.wasm.engine_apply_preset(this.handle, id);
        this.syncControlsFromWasm();
        document.querySelectorAll(".preset-btn").forEach((b) => b.classList.toggle("active", b === btn));
        this.showToast(`PATCH LOADED: ${btn.textContent.trim()}`);
        if (!this.playing) this.renderOnce(0);
      });
    });

    // Built-in test patterns
    document.querySelectorAll(".chip-btn[data-pattern]").forEach((btn) => {
      btn.addEventListener("click", () => {
        if (!this.wasm || !this.handle) return;
        const id = Number(btn.dataset.pattern);
        this.wasm.engine_load_pattern(this.handle, id);
        document.querySelectorAll(".chip-btn[data-pattern]").forEach((b) => b.classList.toggle("active", b === btn));
        this.gifFrozen = false;
        this.updateGifTransportUI();
        this.showToast(`LIGHT TABLE: ${btn.textContent.trim()}`);
        if (!this.playing) this.renderOnce(0);
      });
    });

    // File upload triggers
    const fileInput = document.getElementById("fileInput");
    fileInput.addEventListener("change", (e) => {
      const file = e.target.files?.[0];
      if (file) this.handleFileUpload(file);
      fileInput.value = "";
    });

    document.getElementById("btnUploadPanel").addEventListener("click", () => fileInput.click());

    // Drag and drop onto CRT monitor
    const dropZone = document.getElementById("dropZone");
    let dragDepth = 0;
    dropZone.addEventListener("dragenter", (e) => {
      e.preventDefault();
      dragDepth++;
      dropZone.classList.add("drag-active");
    });
    dropZone.addEventListener("dragover", (e) => {
      e.preventDefault();
    });
    dropZone.addEventListener("dragleave", () => {
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) dropZone.classList.remove("drag-active");
    });
    dropZone.addEventListener("drop", (e) => {
      e.preventDefault();
      dragDepth = 0;
      dropZone.classList.remove("drag-active");
      const file = e.dataTransfer?.files?.[0];
      if (file) this.handleFileUpload(file);
    });

    // Custom Kodalith text artwork projection
    document.getElementById("btnRenderTextCard").addEventListener("click", () => {
      this.projectTextArtwork();
    });

    // Resolution switcher
    document.getElementById("resolutionSelect").addEventListener("change", (e) => {
      if (!this.wasm || !this.handle) return;
      const [w, h] = e.target.value.split("x").map(Number);
      this.width = w;
      this.height = h;
      this.canvas.width = w;
      this.canvas.height = h;
      this.wasm.engine_resize(this.handle, w, h);
      this.showToast(`CRT OUTPUT: ${w}×${h}`);
      if (!this.playing) this.renderOnce(0);
    });

    // Transport buttons
    document.getElementById("btnPlayPause").addEventListener("click", () => this.togglePlay());
    document.getElementById("btnTriggerRamp").addEventListener("click", () => {
      if (!this.wasm || !this.handle) return;
      this.wasm.engine_trigger_ramp(this.handle);
      this.showToast("RAMP TRIGGERED");
    });
    document.getElementById("btnClearTrails").addEventListener("click", () => {
      if (!this.wasm || !this.handle) return;
      this.wasm.engine_clear_phosphor(this.handle);
      if (!this.playing) this.renderOnce(0);
    });
    document.getElementById("btnRandomize").addEventListener("click", () => this.randomizePatch());

    // GIF frame scrubber
    const gifScrubber = document.getElementById("gifFrameScrubber");
    const btnGifPlayToggle = document.getElementById("btnGifPlayToggle");
    gifScrubber.addEventListener("input", () => {
      if (!this.wasm || !this.handle) return;
      this.gifFrozen = true;
      btnGifPlayToggle.textContent = "Resume GIF";
      const frame = Number(gifScrubber.value);
      this.wasm.engine_set_manual_frame(this.handle, frame);
      this.updateGifFrameReadout(frame);
      if (!this.playing) this.renderOnce(0);
    });
    btnGifPlayToggle.addEventListener("click", () => {
      if (!this.wasm || !this.handle) return;
      this.gifFrozen = !this.gifFrozen;
      if (this.gifFrozen) {
        const cur = this.wasm.engine_active_source_frame(this.handle);
        this.wasm.engine_set_manual_frame(this.handle, cur);
        btnGifPlayToggle.textContent = "Resume GIF";
      } else {
        this.wasm.engine_set_manual_frame(this.handle, -1);
        btnGifPlayToggle.textContent = "Freeze Frame";
      }
    });

    // Exports
    document.getElementById("btnExportPng").addEventListener("click", () => this.exportPng());
    document.getElementById("btnExportGif").addEventListener("click", () => this.exportGif());
    document.getElementById("btnRecordWebm").addEventListener("click", () => this.toggleRecordWebm());

    // Patch save/load JSON
    document.getElementById("btnSavePatch").addEventListener("click", () => this.savePatchJson());
    const patchInput = document.getElementById("patchFileInput");
    document.getElementById("btnLoadPatch").addEventListener("click", () => patchInput.click());
    patchInput.addEventListener("change", (e) => {
      const file = e.target.files?.[0];
      if (file) this.loadPatchJson(file);
      patchInput.value = "";
    });

    // Studio manual modal
    const modal = document.getElementById("helpModal");
    document.getElementById("btnHelp").addEventListener("click", () => modal.showModal());
    document.getElementById("btnCloseHelp").addEventListener("click", () => modal.close());
    modal.addEventListener("click", (e) => {
      if (e.target === modal) modal.close();
    });

    // Keyboard shortcuts (ignore when typing in textarea/inputs)
    window.addEventListener("keydown", (e) => {
      const tag = document.activeElement?.tagName;
      if (tag === "TEXTAREA" || tag === "INPUT" || tag === "SELECT") return;
      if (e.code === "Space") {
        e.preventDefault();
        this.togglePlay();
      } else if (e.key === "r" || e.key === "R") {
        if (this.wasm && this.handle) {
          this.wasm.engine_trigger_ramp(this.handle);
          this.showToast("RAMP TRIGGERED");
        }
      } else if (e.key === "s" || e.key === "S") {
        this.exportPng();
      }
    });
  }

  togglePlay() {
    this.playing = !this.playing;
    const btn = document.getElementById("btnPlayPause");
    btn.textContent = this.playing ? "❚❚ Pause" : "▶ Play";
    if (this.playing) {
      this.lastTs = performance.now();
    }
  }

  syncControlsFromWasm() {
    if (!this.wasm || !this.handle) return;
    for (const [id, ctrl] of this.sliders.entries()) {
      const val = this.wasm.engine_get_param(this.handle, id);
      ctrl.input.value = String(val);
      ctrl.val.textContent = this.formatValue(val, ctrl.step);
    }
    for (const [id, sel] of this.selects.entries()) {
      const val = Math.round(this.wasm.engine_get_param(this.handle, id));
      sel.value = String(val);
    }
    const ruttMirror = document.getElementById("ruttModeMirror");
    if (ruttMirror) {
      ruttMirror.value = String(Math.round(this.wasm.engine_get_param(this.handle, 0)));
    }
    for (const [id, cb] of this.checkboxes.entries()) {
      cb.checked = this.wasm.engine_get_param(this.handle, id) >= 0.5;
    }
    for (const [idx, inp] of this.bandInputs.entries()) {
      const packed = this.wasm.engine_get_band_rgb(this.handle, idx);
      inp.value = `#${packed.toString(16).padStart(6, "0")}`;
    }
  }

  async handleFileUpload(file) {
    if (!this.wasm || !this.handle) return;
    const arrayBuf = await file.arrayBuffer();
    const bytes = new Uint8Array(arrayBuf);

    // Primary path: decode GIF (including animated multi-frame!), JPEG, and PNG natively in Rust/WASM
    const ptr = this.wasm.wasm_alloc(bytes.length);
    new Uint8Array(this.wasm.memory.buffer, ptr, bytes.length).set(bytes);
    const status = this.wasm.engine_load_encoded(this.handle, ptr, bytes.length);
    this.wasm.wasm_dealloc(ptr, bytes.length);

    if (status === 0) {
      this.onMediaLoaded(file.name);
      return;
    }

    // Fallback for WebP / AVIF / BMP / SVG via browser ImageBitmap -> raw RGBA into Rust/WASM
    try {
      const bitmap = await createImageBitmap(file);
      const maxDim = 720;
      const scale = Math.min(1, maxDim / Math.max(bitmap.width, bitmap.height));
      const w = Math.max(1, Math.round(bitmap.width * scale));
      const h = Math.max(1, Math.round(bitmap.height * scale));
      const off = document.createElement("canvas");
      off.width = w;
      off.height = h;
      const octx = off.getContext("2d");
      octx.drawImage(bitmap, 0, 0, w, h);
      bitmap.close();
      const imgData = octx.getImageData(0, 0, w, h);
      this.loadRawRgba(w, h, imgData.data, file.name);
    } catch {
      const errMsg = this.readLastError() || "Unsupported or corrupted image file";
      this.showToast(`UPLOAD ERROR: ${errMsg}`, 4000);
    }
  }

  loadRawRgba(width, height, rgbaBytes, label) {
    const ptr = this.wasm.wasm_alloc(rgbaBytes.length);
    new Uint8Array(this.wasm.memory.buffer, ptr, rgbaBytes.length).set(rgbaBytes);
    const rc = this.wasm.engine_load_rgba(this.handle, width, height, ptr, rgbaBytes.length);
    this.wasm.wasm_dealloc(ptr, rgbaBytes.length);
    if (rc === 0) {
      this.onMediaLoaded(label);
    } else {
      this.showToast(`LOAD ERROR: ${this.readLastError()}`, 4000);
    }
  }

  onMediaLoaded(name) {
    document.querySelectorAll(".chip-btn[data-pattern]").forEach((b) => b.classList.remove("active"));
    this.gifFrozen = false;
    this.wasm.engine_set_manual_frame(this.handle, -1);
    this.updateGifTransportUI();
    const frames = this.wasm.engine_source_frame_count(this.handle);
    const sw = this.wasm.engine_source_width(this.handle);
    const sh = this.wasm.engine_source_height(this.handle);
    const label = frames > 1 ? `${name} (${frames} GIF frames · ${sw}×${sh})` : `${name} (${sw}×${sh})`;
    this.showToast(`LOADED: ${label}`, 3200);
    if (!this.playing) this.renderOnce(0);
  }

  projectTextArtwork() {
    if (!this.wasm || !this.handle) return;
    const raw = document.getElementById("customTextInput").value.trim() || "SCANIMATE";
    const lines = raw.split(/\r?\n/).map((s) => s.trim()).filter(Boolean).slice(0, 5);
    const w = 512;
    const h = 384;
    const off = document.createElement("canvas");
    off.width = w;
    off.height = h;
    const ctx = off.getContext("2d");

    ctx.fillStyle = "#000000";
    ctx.fillRect(0, 0, w, h);

    const bandH = h / Math.max(1, lines.length);
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";

    lines.forEach((line, idx) => {
      const cy = bandH * (idx + 0.5);
      // Size text to fit cleanly inside 512px width
      let fontSize = Math.min(84, Math.floor(bandH * 0.72));
      ctx.font = `900 ${fontSize}px Impact, "Arial Black", sans-serif`;
      while (ctx.measureText(line).width > w - 44 && fontSize > 22) {
        fontSize -= 3;
        ctx.font = `900 ${fontSize}px Impact, "Arial Black", sans-serif`;
      }

      // Vertical luminance gradient so the analog Colorizer paints lush multi-color bands
      const grad = ctx.createLinearGradient(0, cy - fontSize * 0.5, 0, cy + fontSize * 0.5);
      grad.addColorStop(0.0, "#ffffff");
      grad.addColorStop(0.55, "#b8b8b8");
      grad.addColorStop(1.0, "#666666");

      ctx.lineWidth = 4;
      ctx.strokeStyle = "#ffffff";
      ctx.strokeText(line, w / 2, cy);
      ctx.fillStyle = grad;
      ctx.fillText(line, w / 2, cy);
    });

    const imgData = ctx.getImageData(0, 0, w, h);
    this.loadRawRgba(w, h, imgData.data, "Kodalith Text Card");
  }

  updateGifTransportUI() {
    if (!this.wasm || !this.handle) return;
    const frames = this.wasm.engine_source_frame_count(this.handle);
    const bar = document.getElementById("gifTransport");
    const scrubber = document.getElementById("gifFrameScrubber");
    const toggle = document.getElementById("btnGifPlayToggle");
    if (frames > 1) {
      bar.classList.remove("hidden");
      scrubber.max = String(frames - 1);
      scrubber.value = "0";
      toggle.textContent = "Freeze Frame";
      this.updateGifFrameReadout(0);
    } else {
      bar.classList.add("hidden");
    }
  }

  updateGifFrameReadout(frameIdx) {
    if (!this.wasm || !this.handle) return;
    const total = this.wasm.engine_source_frame_count(this.handle);
    document.getElementById("gifFrameReadout").textContent = `${frameIdx + 1} / ${total}`;
  }

  randomizePatch() {
    if (!this.wasm || !this.handle) return;
    const rand = (min, max) => min + Math.random() * (max - min);
    const randInt = (min, max) => Math.floor(rand(min, max + 1));

    const mode = randInt(0, 2);
    this.wasm.engine_set_param(this.handle, 0, mode);
    this.wasm.engine_set_param(this.handle, 1, randInt(0, 2));
    this.wasm.engine_set_param(this.handle, 12, rand(-18, 18));
    this.wasm.engine_set_param(this.handle, 13, mode === 1 ? rand(15, 42) : rand(-22, 22));
    this.wasm.engine_set_param(this.handle, 14, rand(-28, 28));
    this.wasm.engine_set_param(this.handle, 16, rand(-0.25, 0.25));
    this.wasm.engine_set_param(this.handle, 18, rand(-0.2, 0.2));
    this.wasm.engine_set_param(this.handle, 19, rand(-0.15, 0.25));

    // Oscillators A & B
    this.wasm.engine_set_param(this.handle, 20, randInt(0, 4));
    this.wasm.engine_set_param(this.handle, 21, randInt(1, 6));
    this.wasm.engine_set_param(this.handle, 22, rand(0.8, 4.5));
    this.wasm.engine_set_param(this.handle, 23, rand(0.05, 0.22));
    this.wasm.engine_set_param(this.handle, 24, rand(-1.5, 1.5));

    this.wasm.engine_set_param(this.handle, 25, randInt(0, 4));
    this.wasm.engine_set_param(this.handle, 26, randInt(0, 7));
    this.wasm.engine_set_param(this.handle, 27, rand(0.6, 3.8));
    this.wasm.engine_set_param(this.handle, 28, rand(0.03, 0.16));
    this.wasm.engine_set_param(this.handle, 29, rand(-1.2, 1.2));

    // Sections
    const sec = Math.random() < 0.45 ? randInt(2, 5) : 1;
    this.wasm.engine_set_param(this.handle, 30, sec);
    this.wasm.engine_set_param(this.handle, 31, sec > 1 ? rand(-0.12, 0.18) : 0);
    this.wasm.engine_set_param(this.handle, 32, sec > 1 ? rand(0.08, 0.3) : 0);
    this.wasm.engine_set_param(this.handle, 33, sec > 1 ? rand(-10, 10) : 0);

    // Rutt/Etra + Colorizer + CRT
    this.wasm.engine_set_param(this.handle, 42, randInt(48, 128));
    this.wasm.engine_set_param(this.handle, 43, rand(0.14, 0.38));
    this.wasm.engine_set_param(this.handle, 48, randInt(1, 5));
    this.wasm.engine_set_param(this.handle, 49, rand(0.75, 1.0));
    this.wasm.engine_set_param(this.handle, 51, rand(-0.45, 0.45));
    this.wasm.engine_set_param(this.handle, 52, rand(0.35, 0.78));
    this.wasm.engine_set_param(this.handle, 53, rand(0.35, 0.7));

    document.querySelectorAll(".preset-btn").forEach((b) => b.classList.remove("active"));
    this.syncControlsFromWasm();
    this.showToast("RANDOM ANALOG PATCH GENERATED");
    if (!this.playing) this.renderOnce(0);
  }

  loop(ts) {
    const dt = Math.min(0.05, Math.max(0.0, (ts - this.lastTs) / 1000));
    this.lastTs = ts;

    if (this.wasm && this.handle && this.playing) {
      this.renderOnce(dt);

      this.fpsAccum += dt;
      this.fpsFrames++;
      if (this.fpsAccum >= 0.4) {
        this.fpsDisplay = Math.round(this.fpsFrames / this.fpsAccum);
        this.fpsAccum = 0;
        this.fpsFrames = 0;
        this.updateTelemetry();
      }
    }

    requestAnimationFrame((nextTs) => this.loop(nextTs));
  }

  renderOnce(dt) {
    const ptr = dt > 0
      ? this.wasm.engine_step_render(this.handle, dt)
      : this.wasm.engine_render_current(this.handle);

    const byteLen = this.width * this.height * 4;
    const view = new Uint8ClampedArray(this.wasm.memory.buffer, ptr, byteLen);
    const imgData = new ImageData(view, this.width, this.height);
    this.ctx.putImageData(imgData, 0, 0);

    // Sync GIF scrubber readout while playing an animated GIF
    const frames = this.wasm.engine_source_frame_count(this.handle);
    if (frames > 1 && !this.gifFrozen) {
      const active = this.wasm.engine_active_source_frame(this.handle);
      const scrubber = document.getElementById("gifFrameScrubber");
      if (scrubber) scrubber.value = String(active);
      this.updateGifFrameReadout(active);
    }
  }

  updateTelemetry() {
    if (!this.wasm || !this.handle) return;
    const frames = this.wasm.engine_source_frame_count(this.handle);
    const sw = this.wasm.engine_source_width(this.handle);
    const sh = this.wasm.engine_source_height(this.handle);
    const srcInfo = frames > 1 ? `GIF ${frames}f ${sw}×${sh}` : `SRC ${sw}×${sh}`;
    this.telemetryEl.textContent = `${srcInfo} · OUT ${this.width}×${this.height} · ${this.fpsDisplay} FPS · WASM`;
  }

  exportPng() {
    const link = document.createElement("a");
    link.download = `scanimate-${Date.now()}.png`;
    link.href = this.canvas.toDataURL("image/png");
    link.click();
    this.showToast("PNG SNAPSHOT SAVED");
  }

  async exportGif() {
    if (!this.wasm || !this.handle) return;
    const btn = document.getElementById("btnExportGif");
    const [ew, eh] = document.getElementById("gifExportSize").value.split("x").map(Number);
    const frameCount = Math.min(120, Math.max(8, Number(document.getElementById("gifExportFrames").value) || 36));
    const fps = Math.min(24, Math.max(6, Number(document.getElementById("gifExportFps").value) || 15));

    btn.disabled = true;
    btn.textContent = "Encoding GIF…";
    this.showToast(`ENCODING ${frameCount}-FRAME GIF IN RUST/WASM…`, 8000);

    // Yield one frame so the UI button state updates before synchronous WASM encoding
    await new Promise((r) => setTimeout(r, 30));

    try {
      const byteLen = this.wasm.engine_export_gif(this.handle, ew, eh, frameCount, fps);
      if (byteLen === 0) {
        throw new Error(this.readLastError() || "GIF export failed");
      }
      const ptr = this.wasm.engine_export_gif_ptr(this.handle);
      const gifCopy = new Uint8Array(this.wasm.memory.buffer, ptr, byteLen).slice();
      const blob = new Blob([gifCopy], { type: "image/gif" });
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.download = `scanimate-${ew}x${eh}-${Date.now()}.gif`;
      link.href = url;
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 5000);
      this.showToast(`GIF EXPORTED (${(byteLen / 1024).toFixed(0)} KB)`, 3500);
    } catch (err) {
      this.showToast(`GIF ERROR: ${err.message}`, 4000);
    } finally {
      btn.disabled = false;
      btn.textContent = "⬇ Export GIF";
    }
  }

  toggleRecordWebm() {
    const btn = document.getElementById("btnRecordWebm");
    if (this.mediaRecorder && this.mediaRecorder.state === "recording") {
      this.mediaRecorder.stop();
      btn.classList.remove("recording");
      btn.textContent = "● Rec WebM";
      return;
    }

    if (!this.canvas.captureStream || typeof MediaRecorder === "undefined") {
      this.showToast("MediaRecorder not supported in this browser", 3500);
      return;
    }

    const stream = this.canvas.captureStream(30);
    const mimeType = MediaRecorder.isTypeSupported("video/webm;codecs=vp9")
      ? "video/webm;codecs=vp9"
      : "video/webm";
    this.recordedChunks = [];
    this.mediaRecorder = new MediaRecorder(stream, { mimeType });
    this.mediaRecorder.ondataavailable = (e) => {
      if (e.data.size > 0) this.recordedChunks.push(e.data);
    };
    this.mediaRecorder.onstop = () => {
      const blob = new Blob(this.recordedChunks, { type: "video/webm" });
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.download = `scanimate-${Date.now()}.webm`;
      link.href = url;
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 5000);
      this.showToast("WEBM VIDEO SAVED", 3000);
    };
    this.mediaRecorder.start();
    btn.classList.add("recording");
    btn.textContent = "■ Stop Rec";
    this.showToast("RECORDING WEBM VIDEO…");
  }

  savePatchJson() {
    if (!this.wasm || !this.handle) return;
    const params = [];
    for (let i = 0; i < TOTAL_PARAMS; i++) {
      params.push(Number(this.wasm.engine_get_param(this.handle, i).toFixed(4)));
    }
    const bands = [];
    for (let b = 0; b < 4; b++) {
      bands.push(`#${this.wasm.engine_get_band_rgb(this.handle, b).toString(16).padStart(6, "0")}`);
    }
    const payload = JSON.stringify({ format: "rust-scanimation-patch-v1", params, bands }, null, 2);
    const blob = new Blob([payload], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.download = `scanimate-patch-${Date.now()}.json`;
    link.href = url;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 3000);
    this.showToast("PATCH JSON EXPORTED");
  }

  async loadPatchJson(file) {
    if (!this.wasm || !this.handle) return;
    try {
      const data = JSON.parse(await file.text());
      if (!Array.isArray(data.params)) throw new Error("Invalid patch format");
      data.params.forEach((val, idx) => {
        if (idx < TOTAL_PARAMS && typeof val === "number") {
          this.wasm.engine_set_param(this.handle, idx, val);
        }
      });
      if (Array.isArray(data.bands)) {
        data.bands.slice(0, 4).forEach((hex, idx) => {
          const [r, g, b] = this.hexToRgb(hex);
          this.wasm.engine_set_band_rgb(this.handle, idx, r, g, b);
        });
      }
      this.syncControlsFromWasm();
      this.showToast(`PATCH LOADED: ${file.name}`);
      if (!this.playing) this.renderOnce(0);
    } catch (err) {
      this.showToast(`INVALID PATCH: ${err.message}`, 3500);
    }
  }

  readLastError() {
    if (!this.wasm || !this.handle) return "";
    const len = this.wasm.engine_last_error_len(this.handle);
    if (len === 0) return "";
    const ptr = this.wasm.engine_last_error_ptr(this.handle);
    return new TextDecoder().decode(new Uint8Array(this.wasm.memory.buffer, ptr, len));
  }

  showToast(message, durationMs = 2200) {
    this.toastEl.textContent = message;
    this.toastEl.classList.add("visible");
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      this.toastEl.classList.remove("visible");
    }, durationMs);
  }

  formatValue(num, step) {
    const s = String(step);
    const decimals = s.includes(".") ? s.split(".")[1].length : 0;
    return num.toFixed(Math.min(2, decimals));
  }

  hexToRgb(hex) {
    const clean = String(hex).replace(/^#/, "");
    const n = parseInt(clean, 16);
    if (Number.isNaN(n)) return [255, 255, 255];
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
}

const app = new ScanimateApp();
app.init();
