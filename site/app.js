(() => {
  "use strict";

  const REPO = "thimira20011/windows-dynamic-island";
  const CACHE_KEY = "wdi_latest_release_v1";
  const CACHE_TTL_MS = 15 * 60 * 1000;

  /* -------------------------------------------------------------------------
   * 1. Exact SVG Silhouette Geometry (ported from ui/src/lib/notchGeometry.ts)
   * ------------------------------------------------------------------------- */
  function shapeUsesShoulders(shape) {
    return shape === "notch";
  }

  function buildTopNotchPath(bodyWidth, height, shoulderRadius, bottomRadius) {
    const r = Math.max(0, Math.min(shoulderRadius, height * 0.45));
    const b = Math.max(0, Math.min(bottomRadius, bodyWidth * 0.45, height - r));
    const totalW = bodyWidth + r * 2;
    return [
      "M 0 0",
      `Q ${r} 0 ${r} ${r}`,
      `L ${r} ${height - b}`,
      `Q ${r} ${height} ${r + b} ${height}`,
      `L ${totalW - r - b} ${height}`,
      `Q ${totalW - r} ${height} ${totalW - r} ${height - b}`,
      `L ${totalW - r} ${r}`,
      `Q ${totalW - r} 0 ${totalW} 0`,
      "Z",
    ].join(" ");
  }

  function buildIslandPath(shape, bodyWidth, height, shoulderRadius, bottomRadius) {
    if (shape === "notch") {
      return buildTopNotchPath(bodyWidth, height, shoulderRadius, bottomRadius);
    }
    const w = Math.max(2, bodyWidth);
    const h = Math.max(2, height);

    if (shape === "floatingPill") {
      const pad = h >= 8 ? 0.5 : 0;
      const x0 = pad;
      const y0 = pad;
      const x1 = w - pad;
      const y1 = h - pad;
      const iw = Math.max(1, x1 - x0);
      const ih = Math.max(1, y1 - y0);
      const r = Math.max(0, Math.min(bottomRadius * 1.08, ih * 0.5, iw * 0.5));
      return [
        `M ${x0 + r} ${y0}`,
        `L ${x1 - r} ${y0}`,
        `A ${r} ${r} 0 0 1 ${x1} ${y0 + r}`,
        `L ${x1} ${y1 - r}`,
        `A ${r} ${r} 0 0 1 ${x1 - r} ${y1}`,
        `L ${x0 + r} ${y1}`,
        `A ${r} ${r} 0 0 1 ${x0} ${y1 - r}`,
        `L ${x0} ${y0 + r}`,
        `A ${r} ${r} 0 0 1 ${x0 + r} ${y0}`,
        "Z",
      ].join(" ");
    }

    if (shape === "flushCapsule") {
      const b = Math.max(0, Math.min(bottomRadius * 1.08, w * 0.45, h));
      return [
        "M 0 0",
        `L 0 ${h - b}`,
        `A ${b} ${b} 0 0 0 ${b} ${h}`,
        `L ${w - b} ${h}`,
        `A ${b} ${b} 0 0 0 ${w} ${h - b}`,
        `L ${w} 0`,
        "Z",
      ].join(" ");
    }

    if (shape === "chamfer") {
      const c = Math.max(0, Math.min(bottomRadius * 0.72, h * 0.45, w * 0.25));
      return [
        "M 0 0",
        `L 0 ${h - c}`,
        `L ${c} ${h}`,
        `L ${w - c} ${h}`,
        `L ${w} ${h - c}`,
        `L ${w} 0`,
        "Z",
      ].join(" ");
    }

    // squircle
    const s = Math.max(0, Math.min(bottomRadius * 1.25, h * 0.88, w * 0.32));
    const ctrl = s * 0.18;
    return [
      "M 0 0",
      `L 0 ${h - s}`,
      `C 0 ${h - ctrl} ${ctrl} ${h} ${s} ${h}`,
      `L ${w - s} ${h}`,
      `C ${w - ctrl} ${h} ${w} ${h - ctrl} ${w} ${h - s}`,
      `L ${w} 0`,
      "Z",
    ].join(" ");
  }

  /* -------------------------------------------------------------------------
   * 2. Live Top-Bezel Interactive Dynamic Island State & Controls
   * ------------------------------------------------------------------------- */
  const SHAPES = ["notch", "floatingPill", "flushCapsule", "chamfer", "squircle"];
  const SHAPE_LABELS = {
    notch: "Notch",
    floatingPill: "Floating",
    flushCapsule: "Capsule",
    chamfer: "Chamfer",
    squircle: "Squircle",
  };
  const SURFACES = ["oledBlack", "liquidGlassDark", "frostedLight"];
  const SURFACE_LABELS = {
    oledBlack: "OLED",
    liquidGlassDark: "Glass",
    frostedLight: "Daylight",
  };

  const state = {
    shape: "notch",
    anchor: "center",
    surface: "liquidGlassDark",
    accent: "#e85d75",
    expanded: false,
    playing: true,
  };

  const dockEl = document.getElementById("island-dock");
  const islandEl = document.getElementById("live-island");
  const svgEl = document.getElementById("island-svg");
  const pathFill = document.getElementById("island-path-fill");
  const pathSpec = document.getElementById("island-path-spec");
  const pathRim = document.getElementById("island-path-rim");
  const innerEl = document.getElementById("island-inner");
  const expandedEl = document.getElementById("island-expanded");
  const expandBtn = document.getElementById("pg-toggle-expand");
  const closeBtn = document.getElementById("island-close-btn");
  const playBtn = document.getElementById("demo-play-btn");
  const eqEl = document.getElementById("compact-eq");
  const expShapeLabel = document.getElementById("exp-shape-label");
  const expSurfaceLabel = document.getElementById("exp-surface-label");

  function renderIsland() {
    const mobileNarrow = window.innerWidth < 680;
    const bodyW = state.expanded
      ? Math.min(580, window.innerWidth - 52)
      : Math.min(286, window.innerWidth - 64);
    const bodyH = state.expanded ? (mobileNarrow ? 256 : 196) : 38;
    const shoulder = shapeUsesShoulders(state.shape) ? (state.expanded ? 16 : 12) : 0;
    const bottomR = state.expanded ? 22 : 18;
    const totalW = bodyW + shoulder * 2;
    const d = buildIslandPath(state.shape, bodyW, bodyH, shoulder, bottomR);

    dockEl.dataset.anchor = state.anchor;
    dockEl.dataset.shape = state.shape;
    document.documentElement.dataset.surface = state.surface;
    document.documentElement.style.setProperty("--accent", state.accent);

    islandEl.style.width = `${totalW}px`;
    islandEl.style.height = `${bodyH}px`;
    islandEl.classList.toggle("is-expanded", state.expanded);
    islandEl.setAttribute("aria-expanded", String(state.expanded));
    expandedEl.setAttribute("aria-hidden", String(!state.expanded));

    svgEl.setAttribute("width", String(totalW));
    svgEl.setAttribute("height", String(bodyH));
    svgEl.setAttribute("viewBox", `0 0 ${totalW} ${bodyH}`);
    pathFill.setAttribute("d", d);
    pathSpec.setAttribute("d", d);
    pathSpec.setAttribute("opacity", state.surface === "oledBlack" ? "0" : "0.5");
    pathRim.setAttribute("d", d);

    innerEl.style.width = `${bodyW}px`;
    innerEl.style.height = `${bodyH}px`;

    expandBtn.textContent = state.expanded ? "Collapse Live Pill ↓" : "Expand Live Pill ↑";
    expShapeLabel.textContent = SHAPE_LABELS[state.shape];
    expSurfaceLabel.textContent = SURFACE_LABELS[state.surface];

    document.querySelectorAll("[data-set-shape]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.setShape === state.shape);
    });
    document.querySelectorAll("[data-set-anchor]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.setAnchor === state.anchor);
    });
    document.querySelectorAll("[data-set-surface]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.setSurface === state.surface);
    });
    document.querySelectorAll("[data-set-accent]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.setAccent === state.accent);
    });
  }

  islandEl.addEventListener("click", (e) => {
    if (e.target.closest("a, button")) return;
    state.expanded = !state.expanded;
    renderIsland();
  });

  islandEl.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      if (e.target !== islandEl) return;
      e.preventDefault();
      state.expanded = !state.expanded;
      renderIsland();
    } else if (e.key === "Escape" && state.expanded) {
      state.expanded = false;
      renderIsland();
    }
  });

  closeBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    state.expanded = false;
    renderIsland();
  });

  expandBtn.addEventListener("click", () => {
    state.expanded = !state.expanded;
    renderIsland();
  });

  playBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    state.playing = !state.playing;
    playBtn.textContent = state.playing ? "❚❚" : "▶";
    eqEl.classList.toggle("paused", !state.playing);
  });

  document.getElementById("demo-cycle-shape").addEventListener("click", (e) => {
    e.stopPropagation();
    const idx = (SHAPES.indexOf(state.shape) + 1) % SHAPES.length;
    state.shape = SHAPES[idx];
    renderIsland();
  });

  document.getElementById("demo-cycle-surface").addEventListener("click", (e) => {
    e.stopPropagation();
    const idx = (SURFACES.indexOf(state.surface) + 1) % SURFACES.length;
    state.surface = SURFACES[idx];
    renderIsland();
  });

  document.querySelectorAll("[data-set-shape]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.shape = btn.dataset.setShape;
      renderIsland();
    });
  });

  document.querySelectorAll("[data-set-anchor]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.anchor = btn.dataset.setAnchor;
      renderIsland();
    });
  });

  document.querySelectorAll("[data-set-surface]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.surface = btn.dataset.setSurface;
      renderIsland();
    });
  });

  document.querySelectorAll("[data-set-accent]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.accent = btn.dataset.setAccent;
      renderIsland();
    });
  });

  window.addEventListener("resize", renderIsland);
  renderIsland();

  /* -------------------------------------------------------------------------
   * 3. Real UI Showcase Tabs
   * ------------------------------------------------------------------------- */
  const SHOWCASE_ITEMS = [
    {
      src: "assets/hero-home.webp",
      alt: "Windows Dynamic Island Liquid Glass Dark Home Hub with wavy media progress, live network sparkline, and drag-to-reorder app dock",
      caption:
        "Liquid Glass Dark Home Hub — animated wavy SMTC progress, live ↓/↑ network sparkline, customizable 2×4 quick actions, and drag-to-reorder app dock.",
    },
    {
      src: "assets/shapes-studio.webp",
      alt: "All 5 Dynamic Island SVG silhouettes: Notch, Floating Pill, Flush Capsule, Chamfer HUD, and Soft Squircle with Left/Center/Right anchor",
      caption:
        "5 zero-overhead SVG silhouettes — Notch, Floating Pill, Flush Capsule, Chamfer HUD, and Soft Squircle — with Left / Center / Right multi-monitor anchoring.",
    },
    {
      src: "assets/productivity-suite.webp",
      alt: "v1.4.0 Clipboard Full-Size Image Preview Lightbox, Multi-Folder Notes, Stopwatch with Lap Splits, and 14 Customizable Home Tiles",
      caption:
        "v1.4.0 Productivity Suite — raw-binary Clipboard image preview with auto-expire (Off/1h/24h/7d), multi-folder Notes, Stopwatch laps, and 14 customizable tiles.",
    },
    {
      src: "assets/smart-dodge.webp",
      alt: "Browser Tab Smart Dodge 4px click-through sliver over tabs plus OLED Black, Liquid Glass Dark, and Frosted Daylight micro-HUDs",
      caption:
        "Browser Tab Smart Dodge retracts to a 4px click-through bezel sliver — paired with OLED Black, Liquid Glass Dark, and WCAG AA Frosted Daylight.",
    },
    {
      src: "assets/daylight-notes.webp",
      alt: "Frosted Daylight WCAG AA Notes, Pomodoro Timer, and Reminders inside Windows Dynamic Island",
      caption:
        "Frosted Daylight (WCAG AA) — high-contrast light glass surface that adapts automatically when Follow Windows Theme is enabled.",
    },
  ];

  const scImg = document.getElementById("showcase-img");
  const scCaption = document.getElementById("showcase-caption-text");
  const scTabs = document.querySelectorAll(".sc-tab");

  scTabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      const idx = Number(tab.dataset.scIdx);
      const item = SHOWCASE_ITEMS[idx];
      if (!item) return;
      scImg.src = item.src;
      scImg.alt = item.alt;
      scCaption.textContent = item.caption;
      scTabs.forEach((t) => {
        const on = t === tab;
        t.classList.toggle("active", on);
        t.setAttribute("aria-selected", String(on));
      });
    });
  });

  /* -------------------------------------------------------------------------
   * 4. Interactive Browser Tab Smart Dodge Sandbox
   * ------------------------------------------------------------------------- */
  const sandboxEl = document.getElementById("dodge-sandbox");
  const sbTabbar = document.getElementById("sb-tabbar");
  const sbBezel = document.getElementById("sb-bezel");
  const sbStatus = document.getElementById("sb-status");
  const sbPage = document.getElementById("sb-active-page");
  const dodgeSimBtn = document.getElementById("dodge-sim-btn");

  function setDodged(dodged) {
    sandboxEl.classList.toggle("is-dodged", dodged);
    sbStatus.textContent = dodged
      ? "STATE: SMART DODGE ACTIVE · Retracted to 4px click-through sliver — click any tab freely!"
      : "STATE: VISIBLE · Move pointer over the tab strip above to trigger Smart Dodge";
  }

  sbTabbar.addEventListener("mouseenter", () => setDodged(true));
  sbBezel.addEventListener("mouseenter", () => setDodged(false));
  sbBezel.addEventListener("click", () => setDodged(false));
  dodgeSimBtn.addEventListener("click", () => {
    setDodged(!sandboxEl.classList.contains("is-dodged"));
  });

  document.querySelectorAll("[data-sb-tab]").forEach((tab) => {
    tab.addEventListener("click", () => {
      document.querySelectorAll("[data-sb-tab]").forEach((t) => t.classList.remove("active"));
      tab.classList.add("active");
      sbPage.innerHTML = `Viewing tab: <strong>${tab.textContent.trim()}</strong>`;
    });
  });

  /* -------------------------------------------------------------------------
   * 5. Copy PowerShell SHA-256 Verification Command
   * ------------------------------------------------------------------------- */
  const copyBtn = document.getElementById("copy-ps-btn");
  const psCmdEl = document.getElementById("ps-verify-cmd");
  copyBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(psCmdEl.textContent.trim());
      copyBtn.textContent = "Copied!";
      window.setTimeout(() => {
        copyBtn.textContent = "Copy Command";
      }, 1800);
    } catch {
      copyBtn.textContent = "Select & Copy";
    }
  });

  /* -------------------------------------------------------------------------
   * 6. Live GitHub Releases Direct-Download Hydration (with 15-min cache)
   * ------------------------------------------------------------------------- */
  function formatMb(bytes) {
    if (!bytes || !Number.isFinite(bytes)) return null;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function applyRelease(rel) {
    if (!rel || !rel.tag_name || !Array.isArray(rel.assets)) return;
    const tag = rel.tag_name;
    document.querySelectorAll(".js-ver").forEach((el) => {
      el.textContent = tag;
    });

    if (rel.published_at) {
      const d = new Date(rel.published_at);
      if (!Number.isNaN(d.getTime())) {
        const relDate = document.getElementById("release-date");
        if (relDate) {
          relDate.textContent = d.toLocaleDateString("en-US", {
            month: "short",
            day: "numeric",
            year: "numeric",
          });
        }
      }
    }

    const setup = rel.assets.find((a) => /setup\.exe$/i.test(a.name));
    const msi = rel.assets.find((a) => /\.msi$/i.test(a.name));
    const portable = rel.assets.find(
      (a) => /\.exe$/i.test(a.name) && !/setup\.exe$/i.test(a.name)
    );
    const sha = rel.assets.find((a) => /SHA256SUMS\.txt$/i.test(a.name));

    if (setup) {
      const sz = formatMb(setup.size);
      ["hero-dl-setup", "dock-setup", "card-setup-link"].forEach((id) => {
        const el = document.getElementById(id);
        if (el) el.href = setup.browser_download_url;
      });
      if (sz) {
        const hs = document.getElementById("hero-setup-size");
        const ds = document.getElementById("dock-setup-size");
        const cs = document.getElementById("card-setup-size");
        if (hs) hs.textContent = `Setup · ${sz}`;
        if (ds) ds.textContent = sz;
        if (cs) cs.textContent = sz;
      }
      psCmdEl.textContent = `Get-FileHash .\\${setup.name} -Algorithm SHA256`;
    }

    if (msi) {
      const sz = formatMb(msi.size);
      ["dock-msi", "card-msi-link"].forEach((id) => {
        const el = document.getElementById(id);
        if (el) el.href = msi.browser_download_url;
      });
      if (sz) {
        const dm = document.getElementById("dock-msi-size");
        const cm = document.getElementById("card-msi-size");
        if (dm) dm.textContent = sz;
        if (cm) cm.textContent = sz;
      }
    }

    if (portable) {
      const sz = formatMb(portable.size);
      ["hero-dl-portable", "dock-portable", "card-portable-link"].forEach((id) => {
        const el = document.getElementById(id);
        if (el) el.href = portable.browser_download_url;
      });
      if (sz) {
        const hp = document.getElementById("hero-portable-size");
        const dp = document.getElementById("dock-portable-size");
        const cp = document.getElementById("card-portable-size");
        if (hp) hp.textContent = sz;
        if (dp) dp.textContent = sz;
        if (cp) cp.textContent = sz;
      }
    }

    if (sha) {
      const shaEl = document.getElementById("dock-sha");
      if (shaEl) shaEl.href = sha.browser_download_url;
    }

    if (rel.html_url) {
      const notesEl = document.getElementById("dock-notes");
      if (notesEl) notesEl.href = rel.html_url;
    }
  }

  async function hydrateLatestRelease() {
    try {
      const cached = sessionStorage.getItem(CACHE_KEY);
      if (cached) {
        const parsed = JSON.parse(cached);
        if (parsed && Date.now() - parsed.ts < CACHE_TTL_MS && parsed.data) {
          applyRelease(parsed.data);
          return;
        }
      }
    } catch {
      // sessionStorage may be unavailable
    }

    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;
      const data = await res.json();
      applyRelease(data);
      try {
        sessionStorage.setItem(CACHE_KEY, JSON.stringify({ ts: Date.now(), data }));
      } catch {
        // ignore storage quota errors
      }
    } catch {
      // Fallback v1.4.0 direct download URLs in HTML remain fully operational
    }
  }

  void hydrateLatestRelease();
})();
