import init, { TheseusEngine } from "./pkg/theseus_web.js";

const GAMES = [
  { title: "Halo 2", cat: "XBOX", hours: "142.8 HRS", color: "#56b847" },
  { title: "The Simpsons Road Rage", cat: "XBOX", hours: "24.2 HRS", color: "#f5c427" },
  { title: "Jet Set Radio Future", cat: "XBOX", hours: "68.5 HRS", color: "#9ee82c" },
  { title: "Baldur's Gate II: Enhanced Edition", cat: "STEAM", hours: "91.0 HRS", color: "#c98b32" },
  { title: "Batman: Arkham City GOTY", cat: "STEAM", hours: "37.4 HRS", color: "#4e7db8" },
  { title: "Brutal Legend", cat: "STEAM", hours: "18.9 HRS", color: "#d64733" },
  { title: "Fallout 2", cat: "GOG", hours: "112.3 HRS", color: "#79b842" },
  { title: "Project Gotham Racing 2", cat: "XBOX", hours: "54.1 HRS", color: "#4dc4b0" },
];

const MEMORY_SAVES = [
  { title: "Halo 2 — Campaign Profile", blocks: "128 BLOCKS" },
  { title: "Jet Set Radio Future — Garage", blocks: "64 BLOCKS" },
  { title: "Project Gotham Racing 2 — Career", blocks: "96 BLOCKS" },
  { title: "Ninja Gaiden Black — Master Ninja", blocks: "48 BLOCKS" },
  { title: "Panzer Dragoon Orta — Save 01", blocks: "32 BLOCKS" },
  { title: "Xbox System Soundtrack Cache", blocks: "256 BLOCKS" },
];

const MUSIC_TRACKS = [
  { title: "Dexter Britain — Chasing Time", url: "assets/music/Chasing Time.mp3", dur: "03:17" },
  { title: "Dexter Britain — Slow Motion Strut", url: "assets/music/Slow Motion Strut.mp3", dur: "03:58" },
  { title: "Test Soundtrack — Creative Commons Song", url: "assets/music/Creative Commons Song.mp3", dur: "02:32" },
];

const INSIGNIA_FEED = [
  { title: "XBL Status: Online (Insignia Live)", right: "PING 18ms" },
  { title: "Milenko — Playing Theseus (UIX Desktop)", right: "ONLINE" },
  { title: "BigJx — Halo 2 (Lockout, Slayer)", right: "JOINABLE" },
  { title: "Rocky5 — Exploring Skins", right: "ONLINE" },
  { title: "Monthly Event: PGR2 Nurburgring Time Trial", right: "LIVE" },
];

const SKINS = [
  "Stock",
  "Blue",
  "Red",
  "Purple",
  "Orange",
  "Yellow",
  "White",
  "Carbon Fiber-White",
  "Project Mayhem",
  "Project Mayhem II",
  "Project Mayhem III",
];

// Audio Manager using Theseus's authentic WAVs + Web Audio API
class AudioManager {
  constructor() {
    this.ctx = null;
    this.enabled = false;
    this.buffers = {};
    this.ambientSrc = null;
    this.musicEl = null;
    this.analyser = null;
    this.freqData = null;
    this.playingTrack = -1;
  }

  async init() {
    if (this.ctx) return;
    this.ctx = new (window.AudioContext || window.webkitAudioContext)();
    const files = {
      a: "assets/audio/a_select.wav",
      b: "assets/audio/b_back.wav",
      scroll: "assets/audio/scroll.wav",
      fwd: "assets/audio/menu_fwd.wav",
      back: "assets/audio/menu_back.wav",
      ambient: "assets/audio/ambient_loop.wav",
    };
    await Promise.all(
      Object.entries(files).map(async ([k, url]) => {
        try {
          const res = await fetch(url);
          const arr = await res.arrayBuffer();
          this.buffers[k] = await this.ctx.decodeAudioData(arr);
        } catch (_) {}
      })
    );
  }

  async toggle() {
    await this.init();
    if (this.ctx.state === "suspended") await this.ctx.resume();
    this.enabled = !this.enabled;
    if (this.enabled) {
      this.startAmbient();
    } else {
      this.stopAmbient();
    }
    return this.enabled;
  }

  startAmbient() {
    if (!this.ctx || !this.buffers.ambient || this.ambientSrc) return;
    const src = this.ctx.createBufferSource();
    src.buffer = this.buffers.ambient;
    src.loop = true;
    const gain = this.ctx.createGain();
    gain.gain.value = 0.25;
    src.connect(gain).connect(this.ctx.destination);
    src.start();
    this.ambientSrc = src;
  }

  stopAmbient() {
    if (this.ambientSrc) {
      try { this.ambientSrc.stop(); } catch (_) {}
      this.ambientSrc = null;
    }
  }

  play(name) {
    if (!this.enabled || !this.ctx || !this.buffers[name]) return;
    const src = this.ctx.createBufferSource();
    src.buffer = this.buffers[name];
    const gain = this.ctx.createGain();
    gain.gain.value = 0.55;
    src.connect(gain).connect(this.ctx.destination);
    src.start();
  }

  async playTrack(idx) {
    await this.init();
    if (this.ctx.state === "suspended") await this.ctx.resume();
    const track = MUSIC_TRACKS[idx];
    if (!track) return;

    if (!this.musicEl) {
      this.musicEl = new Audio();
      this.musicEl.crossOrigin = "anonymous";
      const source = this.ctx.createMediaElementSource(this.musicEl);
      this.analyser = this.ctx.createAnalyser();
      this.analyser.fftSize = 128;
      this.freqData = new Uint8Array(this.analyser.frequencyBinCount);
      source.connect(this.analyser).connect(this.ctx.destination);
    }

    if (this.playingTrack === idx && !this.musicEl.paused) {
      this.musicEl.pause();
      document.getElementById("music-status").textContent = "PAUSED";
      return;
    }

    this.playingTrack = idx;
    this.musicEl.src = track.url;
    await this.musicEl.play();
    document.getElementById("music-status").textContent = "PLAYING";
    document.getElementById("music-now-playing").textContent = track.title.toUpperCase();
  }

  getEnergy() {
    if (!this.analyser || !this.musicEl || this.musicEl.paused) return 0;
    this.analyser.getByteFrequencyData(this.freqData);
    let sum = 0;
    for (let i = 0; i < 16; i++) sum += this.freqData[i];
    return sum / (16 * 255);
  }
}

async function loadImage(url) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = reject;
    img.src = url;
  });
}

async function main() {
  const canvas = document.getElementById("theseus-canvas");
  const audio = new AudioManager();

  const [, meshesRes, sceneRes, matsRes] = await Promise.all([
    init(),
    fetch("assets/meshes.pack"),
    fetch("assets/scene_mainmenu5.json"),
    fetch("assets/materials.json"),
  ]);

  const meshesPack = new Uint8Array(await meshesRes.arrayBuffer());
  const sceneJson = await sceneRes.text();
  const matsJson = await matsRes.text();

  let renderScale = Math.min(window.devicePixelRatio || 1, 2);
  const resizeCanvas = () => {
    canvas.width = Math.max(1, Math.floor(window.innerWidth * renderScale));
    canvas.height = Math.max(1, Math.floor(window.innerHeight * renderScale));
  };
  resizeCanvas();

  const engine = new TheseusEngine(canvas, meshesPack, sceneJson, matsJson);

  // Upload decoded XBX textures
  const [cellImg, orbCellImg] = await Promise.all([
    loadImage("assets/textures/cellwall.png"),
    loadImage("assets/textures/orbcellwall.png"),
  ]);
  engine.upload_texture("cellwall", cellImg);
  engine.upload_texture("orbcellwall", orbCellImg);

  window.addEventListener("resize", () => {
    resizeCanvas();
    engine.resize(canvas.width, canvas.height);
  });

  // State
  let currentScreen = 0; // 0=Main, 1=Memory, 2=Music, 3=Insignia, 4=Launcher, 5=Settings
  let mainPodIdx = 3;
  let subCursor = 0;
  let crtEnabled = false;

  const screens = [
    document.getElementById("screen-mainmenu"),
    document.getElementById("screen-memory"),
    document.getElementById("screen-music"),
    document.getElementById("screen-insignia"),
    document.getElementById("screen-launcher"),
    document.getElementById("screen-settings"),
  ];
  const podItems = Array.from(document.querySelectorAll(".pod-item"));

  function updatePodSelection() {
    podItems.forEach((el, i) => el.classList.toggle("selected", i === mainPodIdx));
    engine.set_selected_pod(mainPodIdx);
  }

  function goToScreen(idx) {
    if (idx === currentScreen) return;
    audio.play(idx === 0 ? "back" : "fwd");
    currentScreen = idx;
    subCursor = 0;
    screens.forEach((s, i) => s.classList.toggle("active", i === idx));
    engine.set_screen(idx);
    renderSubList();
  }

  function applySkin(name) {
    engine.set_skin(name);
    const accent = engine.get_skin_accent_css();
    document.documentElement.style.setProperty("--accent", accent);
    document.documentElement.style.setProperty("--accent-bright", accent);
    document.getElementById("skin-badge").textContent = name.toUpperCase();
  }

  function renderSubList() {
    if (currentScreen === 4) {
      const ul = document.getElementById("launcher-list");
      ul.innerHTML = "";
      GAMES.forEach((g, i) => {
        const li = document.createElement("li");
        if (i === subCursor) li.classList.add("selected");
        li.innerHTML = `<span>${g.title}</span><span class="item-right">${g.cat}</span>`;
        li.onclick = () => {
          subCursor = i;
          audio.play("a");
          renderSubList();
        };
        ul.appendChild(li);
      });
      const g = GAMES[subCursor] || GAMES[0];
      document.getElementById("launcher-orb-title").textContent = g.title.toUpperCase();
      document.getElementById("launcher-orb-art").style.background =
        `radial-gradient(circle at 30% 28%, rgba(255,255,255,0.45), ${g.color} 42%, #071e03 92%)`;
      document.getElementById("launcher-meta").textContent = `TIME PLAYED: ${g.hours}`;
    } else if (currentScreen === 1) {
      const ul = document.getElementById("memory-list");
      ul.innerHTML = "";
      MEMORY_SAVES.forEach((m, i) => {
        const li = document.createElement("li");
        if (i === subCursor) li.classList.add("selected");
        li.innerHTML = `<span>${m.title}</span><span class="item-right">${m.blocks}</span>`;
        li.onclick = () => { subCursor = i; audio.play("scroll"); renderSubList(); };
        ul.appendChild(li);
      });
    } else if (currentScreen === 2) {
      const ul = document.getElementById("music-list");
      ul.innerHTML = "";
      MUSIC_TRACKS.forEach((t, i) => {
        const li = document.createElement("li");
        if (i === subCursor) li.classList.add("selected");
        li.innerHTML = `<span>${t.title}</span><span class="item-right">${t.dur}</span>`;
        li.onclick = () => { subCursor = i; audio.playTrack(i); renderSubList(); };
        ul.appendChild(li);
      });
    } else if (currentScreen === 3) {
      const ul = document.getElementById("insignia-list");
      ul.innerHTML = "";
      INSIGNIA_FEED.forEach((f, i) => {
        const li = document.createElement("li");
        if (i === subCursor) li.classList.add("selected");
        li.innerHTML = `<span>${f.title}</span><span class="item-right">${f.right}</span>`;
        li.onclick = () => { subCursor = i; audio.play("scroll"); renderSubList(); };
        ul.appendChild(li);
      });
    } else if (currentScreen === 5) {
      const ul = document.getElementById("skin-list");
      ul.innerHTML = "";
      SKINS.forEach((s, i) => {
        const li = document.createElement("li");
        if (i === subCursor) li.classList.add("selected");
        li.innerHTML = `<span>${s}</span><span class="item-right">SKIN</span>`;
        li.onclick = () => {
          subCursor = i;
          audio.play("a");
          applySkin(s);
          renderSubList();
        };
        ul.appendChild(li);
      });
    }
  }

  // Pod click handlers
  podItems.forEach((el, i) => {
    el.addEventListener("mouseenter", () => {
      if (mainPodIdx !== i) {
        mainPodIdx = i;
        audio.play("scroll");
        updatePodSelection();
      }
    });
    el.addEventListener("click", () => {
      mainPodIdx = i;
      updatePodSelection();
      goToScreen(Number(el.dataset.screen));
    });
  });

  // Topbar & CRT controls
  const audioBtn = document.getElementById("btn-audio-toggle");
  audioBtn.addEventListener("click", async () => {
    const on = await audio.toggle();
    audioBtn.textContent = on ? "AUDIO: ON" : "AUDIO: OFF";
  });

  const crtBtn = document.getElementById("btn-crt-toggle");
  const crtChk = document.getElementById("crt-enable-chk");
  const syncCrt = () => {
    engine.set_crt(
      crtEnabled,
      parseFloat(document.getElementById("crt-scanline").value),
      parseFloat(document.getElementById("crt-curvature").value),
      parseFloat(document.getElementById("crt-phosphor").value),
      parseFloat(document.getElementById("crt-vignette").value),
      parseFloat(document.getElementById("crt-bloom").value)
    );
    crtBtn.textContent = crtEnabled ? "CRT: ON" : "CRT: OFF";
    crtChk.checked = crtEnabled;
  };
  crtBtn.addEventListener("click", () => { crtEnabled = !crtEnabled; syncCrt(); });
  crtChk.addEventListener("change", () => { crtEnabled = crtChk.checked; syncCrt(); });
  ["crt-scanline", "crt-curvature", "crt-phosphor", "crt-vignette", "crt-bloom"].forEach((id) => {
    document.getElementById(id).addEventListener("input", syncCrt);
  });

  document.getElementById("prompt-back").addEventListener("click", () => goToScreen(0));
  document.getElementById("prompt-a").addEventListener("click", () => handleConfirm());

  function handleConfirm() {
    if (currentScreen === 0) {
      const target = Number(podItems[mainPodIdx].dataset.screen);
      goToScreen(target);
    } else if (currentScreen === 2) {
      audio.playTrack(subCursor);
    } else if (currentScreen === 5) {
      audio.play("a");
      applySkin(SKINS[subCursor]);
    } else {
      audio.play("a");
    }
  }

  function moveCursor(delta) {
    audio.play("scroll");
    if (currentScreen === 0) {
      mainPodIdx = (mainPodIdx + delta + podItems.length) % podItems.length;
      updatePodSelection();
    } else {
      const len =
        currentScreen === 4 ? GAMES.length :
        currentScreen === 1 ? MEMORY_SAVES.length :
        currentScreen === 2 ? MUSIC_TRACKS.length :
        currentScreen === 3 ? INSIGNIA_FEED.length :
        SKINS.length;
      subCursor = (subCursor + delta + len) % len;
      renderSubList();
    }
  }

  window.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "s" || e.key === "S") moveCursor(1);
    else if (e.key === "ArrowUp" || e.key === "w" || e.key === "W") moveCursor(-1);
    else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); handleConfirm(); }
    else if (e.key === "Escape" || e.key === "Backspace" || e.key === "b" || e.key === "B") goToScreen(0);
    else if (e.key === "F4") goToScreen(5);
  });

  window.addEventListener("mousemove", (e) => {
    const nx = (e.clientX / window.innerWidth) * 2 - 1;
    const ny = (e.clientY / window.innerHeight) * 2 - 1;
    engine.set_mouse_parallax(nx, ny);
  });

  // 240Hz+ Render Loop
  let lastTime = performance.now();
  let fpsAccum = 0;
  let fpsFrames = 0;
  let prevPadBtns = [];
  const fpsEl = document.getElementById("fps-counter");
  const ftEl = document.getElementById("frametime-counter");
  const vizFill = document.getElementById("music-viz-fill");

  function pollGamepad() {
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const pad = pads && pads[0];
    if (!pad) return;
    const pressed = (i) => pad.buttons[i]?.pressed && !prevPadBtns[i];
    if (pressed(12)) moveCursor(-1); // D-pad up
    if (pressed(13)) moveCursor(1);  // D-pad down
    if (pressed(0)) handleConfirm(); // A
    if (pressed(1)) goToScreen(0);   // B
    prevPadBtns = pad.buttons.map((b) => b.pressed);
  }

  function frame(now) {
    const dtMs = now - lastTime;
    lastTime = now;
    const dtSec = dtMs * 0.001;

    pollGamepad();

    const energy = audio.getEnergy();
    engine.set_audio_energy(energy);
    if (vizFill && currentScreen === 2) {
      vizFill.style.width = `${Math.min(100, Math.round(energy * 160))}%`;
    }

    const t0 = performance.now();
    try {
      engine.render_frame(dtSec);

      // Position the 5 main menu pods to track the 3D scene at 240Hz
      if (currentScreen === 0) {
        const anchors = engine.get_pod_anchors();
        const w = window.innerWidth;
        const h = window.innerHeight;
        for (let i = 0; i < podItems.length; i++) {
          const sx = anchors[i * 2] * w;
          const sy = anchors[i * 2 + 1] * h;
          if (Number.isFinite(sx) && Number.isFinite(sy)) {
            podItems[i].style.left = `${sx.toFixed(1)}px`;
            podItems[i].style.top = `${sy.toFixed(1)}px`;
          }
        }
      }
    } catch (err) {
      console.error("Theseus render_frame error:", err);
      return;
    }
    const renderMs = performance.now() - t0;

    // If software WebGL2 is slow (>60ms/frame), reduce internal resolution for responsiveness
    if (renderMs > 60 && renderScale > 0.4) {
      renderScale = 0.4;
      resizeCanvas();
      engine.resize(canvas.width, canvas.height);
    }

    fpsAccum += dtMs;
    fpsFrames++;
    if (fpsAccum >= 250) {
      const fps = Math.round((fpsFrames * 1000) / fpsAccum);
      const avgMs = (fpsAccum / fpsFrames).toFixed(2);
      fpsEl.textContent = `${fps} FPS`;
      ftEl.textContent = `${avgMs} ms`;
      fpsAccum = 0;
      fpsFrames = 0;
    }

    if (renderMs > 40) {
      setTimeout(() => requestAnimationFrame(frame), Math.min(250, Math.round(renderMs)));
    } else {
      requestAnimationFrame(frame);
    }
  }

  updatePodSelection();
  requestAnimationFrame(frame);
}

main().catch((err) => console.error("Theseus init failed:", err));
