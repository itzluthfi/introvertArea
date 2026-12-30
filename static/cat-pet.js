/* Introvert Cat Engine v2 — Playable Oneko/CatCursor-Inspired Canvas 2D Sticker Pet
   4 fur variants · Follow-Cursor Roam + Drag & Carry + Pet Hearts + Typing Bongo + Click/Scroll React
   Pure GPU translate3d movement · 24fps cap · pause-on-scroll · zero layout reflows */
(function (global) {
  const VARIANTS = {
    introvert: { body: "#14141a", innerEar: "#3f3f46", eye: "#fafafa", pupil: "#0c0c10", nose: "#e4e4e7", stripe: null, outline: "#fafafa", heart: "#f43f5e" },
    obsidian:  { body: "#0c0c11", innerEar: "#27272a", eye: "#fbbf24", pupil: "#09090b", nose: "#fda4af", stripe: null, outline: "#ffffff", heart: "#fb7185" },
    ginger:    { body: "#e87a2e", innerEar: "#fda4af", eye: "#4ade80", pupil: "#0c0c10", nose: "#fb7185", stripe: "#b84f14", outline: "#ffffff", heart: "#fb7185" },
    snow:      { body: "#f4f4f8", innerEar: "#fda4af", eye: "#38bdf8", pupil: "#0c0c10", nose: "#fb7185", stripe: "#e4e4ec", outline: "#18181b", heart: "#f43f5e" },
  };

  class IntrovertCat {
    constructor(canvas, opts = {}) {
      this.canvas = canvas;
      this.ctx = canvas.getContext("2d");
      this.dockEl = opts.dockEl || null;
      this.onModeChange = typeof opts.onModeChange === "function" ? opts.onModeChange : null;
      this.size = opts.size || 72;
      this.variant = VARIANTS[opts.variant] ? opts.variant : "obsidian";
      this.mode = this.dockEl ? (opts.mode === "dock" ? "dock" : "follow") : "dock"; // follow | dock
      this.state = "idle"; // idle | run | drag | click | happy | typing | scroll | loading | sleep | alert
      this.contextMode = opts.contextMode || "none"; // none | watch | read
      this.soundBubble = opts.soundBubble !== false;
      this.paused = false;

      this.dpr = Math.min(window.devicePixelRatio || 1, 2);
      this.resize(this.size);

      this.t = 0;
      this.lastFrame = performance.now();
      this.lastActive = performance.now();
      this.blinkTimer = 2.4;
      this.blinkVal = 0;
      this.earTwitch = 0;
      this.earTimer = 4.2;

      // World position (top-left of dockEl in viewport coordinates)
      this.posX = Math.max(16, window.innerWidth - this.size - 20);
      this.posY = Math.max(80, window.innerHeight - this.size - 20);
      this.cursorX = this.posX + this.size / 2;
      this.cursorY = this.posY + this.size / 2;
      this.facing = 1; // 1 = right, -1 = left
      this.runPhase = 0;
      this.typePhase = 0;

      // Drag state
      this.dragging = false;
      this.dragOffX = 0;
      this.dragOffY = 0;
      this.dragMoved = false;

      // Spring-smoothed pointer & motion state
      this.targetX = 0; this.targetY = 0;
      this.lookX = 0; this.lookY = 0;
      this.bounce = 0; this.bounceV = 0;
      this.tailPhase = 0;
      this.bubbleText = "";
      this.bubbleAlpha = 0;
      this.hearts = [];
      this.stateUntil = 0;
      this.scrollDir = 0;
      this.raf = null;
      this._rect = null;
      this._scrollPauseUntil = 0;

      if (this.dockEl) {
        this.dockEl.style.left = "0px";
        this.dockEl.style.top = "0px";
        this.dockEl.style.right = "auto";
        this.dockEl.style.bottom = "auto";
        this.dockEl.style.willChange = "transform";
        this._snapToDock();
      }

      this._updateRect = () => {
        if (this.dockEl) {
          this.posX = Math.min(this.posX, Math.max(10, window.innerWidth - this.size - 12));
          this.posY = Math.min(this.posY, Math.max(60, window.innerHeight - this.size - 16));
          if (this.mode === "dock") this._snapToDock();
          else this._applyTransform();
        } else {
          const r = this.canvas.getBoundingClientRect();
          if (r.width) this._rect = { cx: r.left + r.width / 2, cy: r.top + r.height / 2 };
        }
      };

      this._onMove = (e) => {
        if (this.paused) return;
        this.cursorX = e.clientX;
        this.cursorY = e.clientY;
        if (this.dragging && this.dockEl) {
          this.dragMoved = true;
          this.posX = Math.max(4, Math.min(window.innerWidth - this.size - 4, e.clientX - this.dragOffX));
          this.posY = Math.max(4, Math.min(window.innerHeight - this.size - 4, e.clientY - this.dragOffY));
          this._applyTransform();
          this.lastActive = performance.now();
          return;
        }
        let cx, cy;
        if (this.dockEl) {
          cx = this.posX + this.size / 2;
          cy = this.posY + this.size / 2;
        } else {
          if (!this._rect) this._updateRect();
          if (!this._rect) return;
          cx = this._rect.cx;
          cy = this._rect.cy;
        }
        const dx = (e.clientX - cx) / 140;
        const dy = (e.clientY - cy) / 140;
        this.targetX = Math.max(-1, Math.min(1, dx));
        this.targetY = Math.max(-1, Math.min(1, dy));
        if (this.state === "sleep") this.wake("idle");
        this.lastActive = performance.now();
      };

      this._onGlobalDown = (e) => {
        if (this.paused || e.target === this.canvas) return;
        this.lastActive = performance.now();
        if (this.state === "sleep") this.wake("idle");
        if (this.state !== "run" && this.state !== "drag") {
          this.bounceV = Math.max(this.bounceV, 2.8);
          this.earTwitch = 1.0;
        }
      };

      this._onKeyDown = (e) => {
        if (this.paused || e.ctrlKey || e.metaKey || e.altKey) return;
        const tag = (e.target && e.target.tagName) || "";
        if (tag === "INPUT" || tag === "TEXTAREA") {
          this.lastActive = performance.now();
          this.typePhase += 1;
          if (this.state !== "drag" && this.state !== "run") {
            this.setTempState("typing", 0.55);
          }
        }
      };

      this._onScroll = () => {
        this._scrollPauseUntil = performance.now() + 120;
      };

      this._onPointerDown = (e) => {
        if (!this.dockEl || e.button !== 0) return;
        this.dragging = true;
        this.dragMoved = false;
        this.dragOffX = e.clientX - this.posX;
        this.dragOffY = e.clientY - this.posY;
        this.state = "drag";
        this.stateUntil = Infinity;
        this.lastActive = performance.now();
        if (this.canvas.setPointerCapture) {
          try { this.canvas.setPointerCapture(e.pointerId); } catch {}
        }
      };

      this._onPointerUp = (e) => {
        if (!this.dragging) return;
        this.dragging = false;
        this.state = "idle";
        this.stateUntil = 0;
        this.bounceV = 4.2;
        if (this.canvas.releasePointerCapture) {
          try { this.canvas.releasePointerCapture(e.pointerId); } catch {}
        }
        if (this.dragMoved) {
          this.showBubble("hop!");
        }
      };

      this._onEnter = () => {
        this.lastActive = performance.now();
        if (this.state !== "alert" && this.state !== "loading" && this.state !== "run" && this.state !== "drag") {
          this.setTempState("happy", 1.0);
        }
      };

      this._onClick = () => {
        if (this.dragMoved) { this.dragMoved = false; return; }
        this.lastActive = performance.now();
        this.bounceV = 6.8;
        this.setTempState("click", 1.05);
        this.spawnHearts(3);
        if (this.soundBubble) {
          const words = ["meow~", "purr~", "nya!", "♥"];
          this.showBubble(words[Math.floor(Math.random() * words.length)]);
        }
      };

      this._onDblClick = () => {
        if (!this.dockEl) return;
        const next = this.mode === "follow" ? "dock" : "follow";
        this.setMode(next);
        this.bounceV = 6.2;
        this.spawnHearts(4);
        this.showBubble(next === "follow" ? "ayo main!" : "duduk dulu~");
        if (this.onModeChange) this.onModeChange(next);
      };

      window.addEventListener("pointermove", this._onMove, { passive: true });
      window.addEventListener("pointerdown", this._onGlobalDown, { passive: true });
      window.addEventListener("keydown", this._onKeyDown, { passive: true });
      window.addEventListener("resize", this._updateRect, { passive: true });
      window.addEventListener("scroll", this._onScroll, { passive: true });
      canvas.addEventListener("pointerdown", this._onPointerDown);
      window.addEventListener("pointerup", this._onPointerUp, { passive: true });
      canvas.addEventListener("pointerenter", this._onEnter);
      canvas.addEventListener("click", this._onClick);
      canvas.addEventListener("dblclick", this._onDblClick);
      this.start();
    }

    _snapToDock() {
      const bottomPad = window.innerWidth <= 820 ? 80 : 18;
      this.posX = Math.max(12, window.innerWidth - this.size - 16);
      this.posY = Math.max(64, window.innerHeight - this.size - bottomPad);
      this._applyTransform();
    }

    _applyTransform() {
      if (!this.dockEl) return;
      this.dockEl.style.transform = `translate3d(${Math.round(this.posX)}px, ${Math.round(this.posY)}px, 0)`;
    }

    setMode(m) {
      if (!this.dockEl) return;
      this.mode = m === "dock" ? "dock" : "follow";
      if (this.mode === "dock") {
        this._snapToDock();
        if (this.state === "run") this.state = "idle";
      }
    }

    resize(size) {
      this.size = size;
      this.canvas.width = Math.round(size * this.dpr);
      this.canvas.height = Math.round(size * this.dpr);
      this.canvas.style.width = `${size}px`;
      this.canvas.style.height = `${size}px`;
    }

    setVariant(v) { if (VARIANTS[v]) this.variant = v; }
    setContext(mode) { this.contextMode = mode || "none"; }
    setAlert(on) {
      if (on) { this.state = "alert"; this.stateUntil = Infinity; this.bounceV = 4.2; }
      else if (this.state === "alert") { this.state = "idle"; this.stateUntil = 0; }
    }
    setLoading(on) {
      if (on) { this.state = "loading"; this.stateUntil = Infinity; }
      else if (this.state === "loading") { this.state = "idle"; this.stateUntil = 0; }
    }
    nudgeScroll(dir) {
      this.scrollDir = dir > 0 ? 1 : -1;
      this.lastActive = performance.now();
      if (this.state === "idle" || this.state === "sleep") this.setTempState("scroll", 0.55);
    }
    setTempState(st, sec) {
      if (this.state === "alert" || this.state === "loading" || this.state === "drag") return;
      this.state = st;
      this.stateUntil = this.t + sec;
    }
    wake(st = "idle") {
      this.state = st;
      this.lastActive = performance.now();
    }
    showBubble(txt) {
      this.bubbleText = txt;
      this.bubbleAlpha = 1.5;
    }
    spawnHearts(n = 3) {
      for (let i = 0; i < n; i++) {
        this.hearts.push({
          x: (Math.random() - 0.5) * 28,
          y: -18 - Math.random() * 10,
          vx: (Math.random() - 0.5) * 18,
          vy: -24 - Math.random() * 18,
          life: 1.0,
          s: 0.75 + Math.random() * 0.45,
        });
      }
    }
    setPaused(p) {
      this.paused = Boolean(p);
      if (!this.paused && !this.raf) this.start();
    }

    start() {
      if (this.raf) return;
      const tick = (now) => {
        this.raf = null;
        if (this.paused || document.hidden) {
          this.lastFrame = now;
          if (!this.paused) this.raf = requestAnimationFrame(tick);
          return;
        }
        const rawDt = (now - this.lastFrame) / 1000;
        const minInterval = this.state === "sleep" ? 0.11 : 0.04; // ~24fps active, ~9fps sleep
        if ((!this.dragging && now < this._scrollPauseUntil) || rawDt < minInterval) {
          this.raf = requestAnimationFrame(tick);
          return;
        }
        const dt = Math.min(0.065, Math.max(0.001, rawDt));
        this.lastFrame = now;
        this.update(dt, now);
        this.draw();
        this.raf = requestAnimationFrame(tick);
      };
      this.raf = requestAnimationFrame(tick);
    }

    destroy() {
      this.paused = true;
      if (this.raf) cancelAnimationFrame(this.raf);
      window.removeEventListener("pointermove", this._onMove);
      window.removeEventListener("pointerdown", this._onGlobalDown);
      window.removeEventListener("keydown", this._onKeyDown);
      window.removeEventListener("resize", this._updateRect);
      window.removeEventListener("scroll", this._onScroll);
      window.removeEventListener("pointerup", this._onPointerUp);
      this.canvas.removeEventListener("pointerdown", this._onPointerDown);
      this.canvas.removeEventListener("pointerenter", this._onEnter);
      this.canvas.removeEventListener("click", this._onClick);
      this.canvas.removeEventListener("dblclick", this._onDblClick);
    }

    update(dt, now) {
      this.t += dt;
      if (this.stateUntil > 0 && this.stateUntil !== Infinity && this.t >= this.stateUntil) {
        this.state = "idle";
        this.stateUntil = 0;
      }

      // Follow-cursor locomotion (Oneko-style, stops ~54px beside cursor so it never blocks clicks!)
      if (this.dockEl && this.mode === "follow" && !this.dragging && this.state !== "click" && this.state !== "typing") {
        const cx = this.posX + this.size / 2;
        const cy = this.posY + this.size / 2;
        const dx = this.cursorX - cx;
        const dy = this.cursorY - cy;
        const dist = Math.hypot(dx, dy);
        if (dist > 78) {
          const speed = Math.min(260, 95 + dist * 0.65);
          const step = Math.min(dist - 54, speed * dt);
          this.posX = Math.max(8, Math.min(window.innerWidth - this.size - 8, this.posX + (dx / dist) * step));
          this.posY = Math.max(58, Math.min(window.innerHeight - this.size - 16, this.posY + (dy / dist) * step));
          this._applyTransform();
          if (Math.abs(dx) > 8) this.facing = dx >= 0 ? 1 : -1;
          this.runPhase += dt * 15;
          if (this.state !== "alert" && this.state !== "loading") this.state = "run";
          this.lastActive = now;
        } else if (this.state === "run") {
          this.state = "idle";
        }
      }

      // Auto-sleep after 65s idle
      if (this.state === "idle" && now - this.lastActive > 65000) {
        this.state = "sleep";
      }

      // Smooth eye/head tracking
      const trackSpeed = 1 - Math.exp(-10 * dt);
      const tx = this.state === "scroll" ? 0 : this.state === "sleep" ? 0 : this.targetX;
      const ty = this.state === "scroll" ? this.scrollDir * 0.7 : this.state === "sleep" ? 0.3 : this.targetY;
      this.lookX += (tx - this.lookX) * trackSpeed;
      this.lookY += (ty - this.lookY) * trackSpeed;

      // Spring bounce
      this.bounceV += (-95 * this.bounce - 11 * this.bounceV) * dt;
      this.bounce += this.bounceV * dt;

      // Blink timer
      this.blinkTimer -= dt;
      if (this.blinkTimer <= 0) {
        this.blinkTimer = 2.6 + Math.random() * 3.2;
        this.blinkVal = 1.0;
      }
      if (this.blinkVal > 0) this.blinkVal = Math.max(0, this.blinkVal - dt * 6.5);

      // Ear twitch
      this.earTimer -= dt;
      if (this.earTimer <= 0) {
        this.earTimer = 3.2 + Math.random() * 4.2;
        this.earTwitch = 1.0;
      }
      if (this.earTwitch > 0) this.earTwitch = Math.max(0, this.earTwitch - dt * 5.0);

      // Tail sway speed depends on mood
      const tailRate = this.state === "run" ? 7.5 : this.state === "happy" || this.state === "click" ? 5.6 : this.state === "alert" ? 4.4 : this.state === "sleep" ? 0.9 : 2.3;
      this.tailPhase += dt * tailRate;

      if (this.bubbleAlpha > 0) this.bubbleAlpha = Math.max(0, this.bubbleAlpha - dt * 1.1);

      // Update floating hearts
      for (let i = this.hearts.length - 1; i >= 0; i--) {
        const h = this.hearts[i];
        h.x += h.vx * dt;
        h.y += h.vy * dt;
        h.life -= dt * 1.25;
        if (h.life <= 0) this.hearts.splice(i, 1);
      }
    }

    draw() {
      const ctx = this.ctx;
      const S = this.size;
      const v = VARIANTS[this.variant] || VARIANTS.obsidian;
      ctx.save();
      ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
      ctx.clearRect(0, 0, S, S);

      const u = S / 100;
      const running = this.state === "run";
      const sleeping = this.state === "sleep";
      const dragging = this.state === "drag";
      const typing = this.state === "typing";
      const runBob = running ? Math.abs(Math.sin(this.runPhase)) * -5.2 : 0;
      const breath = Math.sin(this.t * (sleeping ? 1.5 : 2.8)) * 1.4;
      const jumpY = -Math.max(0, this.bounce) * 7.5 + runBob;

      // Ground shadow (hidden when picked up)
      if (!dragging) {
        ctx.save();
        ctx.beginPath();
        ctx.ellipse(50 * u, 86 * u, (26 - Math.max(0, this.bounce) * 3) * u, 6 * u, 0, 0, Math.PI * 2);
        ctx.fillStyle = "rgba(0,0,0,0.34)";
        ctx.fill();
        ctx.restore();
      }

      ctx.translate(50 * u, (56 + breath * 0.45 + jumpY) * u);
      const tilt = dragging ? Math.sin(this.t * 9) * 0.14 : (running ? this.facing * 0.11 : this.lookX * 0.085);
      ctx.rotate(tilt);

      const drawTailAndBody = (outlinePass) => {
        // Multi-segment Bezier tail
        const sway = Math.sin(this.tailPhase) * (sleeping ? 4 : running ? 14 : 11);
        const dir = running ? -this.facing : 1;
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(15 * dir * u, 16 * u);
        ctx.bezierCurveTo(
          (33 * dir + sway * 0.3) * u, (15 - sway * 0.2) * u,
          (37 * dir + sway) * u, (-3 - Math.abs(sway) * 0.3) * u,
          (29 * dir + sway * 0.85) * u, (-17 + sway * 0.25) * u
        );
        ctx.lineCap = "round";
        ctx.lineWidth = (outlinePass ? 13 : 7.2) * u;
        ctx.strokeStyle = outlinePass ? v.outline : v.body;
        ctx.stroke();
        ctx.restore();

        // Body (stretches slightly when running or dangling!)
        ctx.beginPath();
        if (sleeping) {
          ctx.ellipse(0, 14 * u, 25 * u, 15 * u, 0, 0, Math.PI * 2);
        } else if (dragging) {
          ctx.ellipse(0, 17 * u, 16 * u, 22 * u, 0, 0, Math.PI * 2);
        } else if (running) {
          ctx.ellipse(0, 13 * u, 22 * u, 15 * u, 0, 0, Math.PI * 2);
        } else {
          ctx.ellipse(0, 13 * u, 20 * u, 17 * u, 0, 0, Math.PI * 2);
        }
        if (outlinePass) {
          ctx.lineWidth = 6 * u;
          ctx.strokeStyle = v.outline;
          ctx.stroke();
        } else {
          ctx.fillStyle = v.body;
          ctx.fill();
        }

        // Head + pointed ears
        const headY = sleeping ? 6 : dragging ? -12 : -10;
        const earLift = (this.state === "alert" ? 3.5 : 0) + Math.sin(this.earTwitch * Math.PI) * 2.8;
        ctx.save();
        ctx.translate((running ? this.facing * 3.2 : this.lookX * 2.5) * u, (headY + this.lookY * 1.6) * u);

        ctx.beginPath();
        ctx.moveTo(-18 * u, -4 * u);
        ctx.lineTo(-22 * u, (-26 - earLift) * u);
        ctx.lineTo(-4 * u, -16 * u);
        ctx.quadraticCurveTo(0, -18 * u, 4 * u, -16 * u);
        ctx.lineTo(22 * u, (-26 - earLift * 0.4) * u);
        ctx.lineTo(18 * u, -4 * u);
        ctx.bezierCurveTo(21 * u, 10 * u, 12 * u, 18 * u, 0, 18 * u);
        ctx.bezierCurveTo(-12 * u, 18 * u, -21 * u, 10 * u, -18 * u, -4 * u);
        ctx.closePath();

        if (outlinePass) {
          ctx.lineWidth = 6 * u;
          ctx.lineJoin = "round";
          ctx.strokeStyle = v.outline;
          ctx.stroke();
        } else {
          ctx.fillStyle = v.body;
          ctx.fill();

          ctx.fillStyle = v.innerEar;
          ctx.beginPath();
          ctx.moveTo(-16 * u, -8 * u); ctx.lineTo(-18.5 * u, (-21 - earLift * 0.8) * u); ctx.lineTo(-8 * u, -14 * u); ctx.closePath(); ctx.fill();
          ctx.beginPath();
          ctx.moveTo(16 * u, -8 * u); ctx.lineTo(18.5 * u, (-21 - earLift * 0.3) * u); ctx.lineTo(8 * u, -14 * u); ctx.closePath(); ctx.fill();

          if (v.stripe) {
            ctx.strokeStyle = v.stripe;
            ctx.lineWidth = 2.2 * u;
            ctx.lineCap = "round";
            for (const sx of [-5, 0, 5]) {
              ctx.beginPath();
              ctx.moveTo(sx * u, -14 * u);
              ctx.lineTo(sx * 0.8 * u, -8 * u);
              ctx.stroke();
            }
          }

          // Eyes
          const eyeY = 0;
          const isHappy = this.state === "happy" || this.state === "click";
          const isBlink = this.blinkVal > 0.45;
          for (const ex of [-8.5, 8.5]) {
            if (sleeping) {
              ctx.strokeStyle = v.eye;
              ctx.lineWidth = 2.2 * u;
              ctx.lineCap = "round";
              ctx.beginPath();
              ctx.arc(ex * u, (eyeY + 1) * u, 3.8 * u, 0.15 * Math.PI, 0.85 * Math.PI);
              ctx.stroke();
            } else if (isHappy) {
              ctx.strokeStyle = v.eye;
              ctx.lineWidth = 2.5 * u;
              ctx.lineCap = "round";
              ctx.beginPath();
              ctx.arc(ex * u, (eyeY + 2) * u, 4.2 * u, 1.15 * Math.PI, 1.85 * Math.PI);
              ctx.stroke();
            } else if (isBlink) {
              ctx.strokeStyle = v.eye;
              ctx.lineWidth = 2.2 * u;
              ctx.beginPath();
              ctx.moveTo((ex - 4) * u, eyeY * u);
              ctx.lineTo((ex + 4) * u, eyeY * u);
              ctx.stroke();
            } else {
              const lx = running ? this.facing * 1.8 : this.lookX * 1.7;
              const ly = dragging ? 1.2 : this.lookY * 1.4;
              ctx.fillStyle = v.eye;
              ctx.beginPath();
              ctx.ellipse(ex * u, eyeY * u, 4.5 * u, 5.2 * u, 0, 0, Math.PI * 2);
              ctx.fill();
              ctx.fillStyle = v.pupil;
              ctx.beginPath();
              ctx.ellipse((ex + lx) * u, (eyeY + ly) * u, 2.2 * u, 3.3 * u, 0, 0, Math.PI * 2);
              ctx.fill();
              ctx.fillStyle = "#ffffff";
              ctx.beginPath();
              ctx.arc((ex - 1.3 + lx * 0.35) * u, (eyeY - 1.8) * u, 1.15 * u, 0, Math.PI * 2);
              ctx.fill();
            }
          }

          // Cute nose
          ctx.fillStyle = v.nose;
          ctx.beginPath();
          ctx.moveTo(-2.3 * u, 5.5 * u);
          ctx.lineTo(2.3 * u, 5.5 * u);
          ctx.lineTo(0, 8.2 * u);
          ctx.closePath();
          ctx.fill();

          // Contextual accessories
          if (!sleeping && this.contextMode === "watch") {
            ctx.strokeStyle = "#a1a1aa";
            ctx.lineWidth = 2.4 * u;
            ctx.beginPath();
            ctx.arc(0, -4 * u, 21.5 * u, 1.15 * Math.PI, 1.85 * Math.PI);
            ctx.stroke();
            ctx.fillStyle = "#e4e4e7";
            ctx.beginPath(); ctx.roundRect(-23 * u, -6 * u, 4.5 * u, 11 * u, 2 * u); ctx.fill();
            ctx.beginPath(); ctx.roundRect(18.5 * u, -6 * u, 4.5 * u, 11 * u, 2 * u); ctx.fill();
          } else if (!sleeping && this.contextMode === "read") {
            ctx.strokeStyle = "#d4d4d8";
            ctx.lineWidth = 1.6 * u;
            ctx.beginPath(); ctx.arc(-8.5 * u, 0, 6.2 * u, 0, Math.PI * 2); ctx.stroke();
            ctx.beginPath(); ctx.arc(8.5 * u, 0, 6.2 * u, 0, Math.PI * 2); ctx.stroke();
            ctx.beginPath(); ctx.moveTo(-2.3 * u, 0); ctx.lineTo(2.3 * u, 0); ctx.stroke();
          }
        }
        ctx.restore();

        // Front paws (running cycle / bongo typing / dangling drag / wave click!)
        if (!sleeping) {
          let lOffX = 0, lOffY = 0, rOffX = 0, rOffY = 0;
          if (running) {
            lOffX = Math.sin(this.runPhase) * 7;
            lOffY = Math.cos(this.runPhase) * 3.5;
            rOffX = -lOffX;
            rOffY = -lOffY;
          } else if (typing) {
            const alt = this.typePhase % 2 === 0;
            lOffY = alt ? -8 : 0;
            rOffY = alt ? 0 : -8;
          } else if (dragging) {
            lOffY = 8 + Math.sin(this.t * 14) * 3;
            rOffY = 8 - Math.sin(this.t * 14) * 3;
          } else if (this.state === "click") {
            lOffY = -Math.max(0, Math.sin(this.t * 24) * 7);
          }
          ctx.fillStyle = outlinePass ? v.outline : v.body;
          const r = (outlinePass ? 7.2 : 4.8) * u;
          ctx.beginPath(); ctx.ellipse((-9 + lOffX) * u, (26 + lOffY) * u, r, r * 0.72, 0, 0, Math.PI * 2); ctx.fill();
          ctx.beginPath(); ctx.ellipse((9 + rOffX) * u, (26 + rOffY) * u, r, r * 0.72, 0, 0, Math.PI * 2); ctx.fill();
        }
      };

      drawTailAndBody(true);
      drawTailAndBody(false);

      // Floating hearts when petted
      for (const h of this.hearts) {
        ctx.save();
        ctx.globalAlpha = Math.max(0, Math.min(1, h.life));
        ctx.fillStyle = v.heart;
        ctx.font = `700 ${Math.round(13 * h.s * u)}px system-ui, sans-serif`;
        ctx.textAlign = "center";
        ctx.fillText("♥", h.x * u, h.y * u);
        ctx.restore();
      }

      if (this.state === "loading") {
        ctx.save();
        ctx.translate(-22 * u, 22 * u);
        ctx.rotate(this.t * 5);
        ctx.fillStyle = "#f59e0b";
        ctx.beginPath(); ctx.arc(0, 0, 6 * u, 0, Math.PI * 2); ctx.fill();
        ctx.strokeStyle = "#92400e";
        ctx.lineWidth = 1.2 * u;
        ctx.beginPath(); ctx.arc(0, 0, 4 * u, 0, Math.PI); ctx.stroke();
        ctx.restore();
      }

      if (sleeping) {
        const zt = (this.t * 0.8) % 1;
        ctx.save();
        ctx.globalAlpha = Math.sin(zt * Math.PI) * 0.85;
        ctx.font = `700 ${Math.round(11 * u)}px ui-monospace, monospace`;
        ctx.fillStyle = "#d4d4d8";
        ctx.fillText("zZz", (16 + zt * 8) * u, (-14 - zt * 14) * u);
        ctx.restore();
      }

      if (this.state === "alert") {
        const pulse = 0.7 + 0.3 * Math.sin(this.t * 6);
        ctx.save();
        ctx.fillStyle = `rgba(34, 197, 94, ${pulse})`;
        ctx.beginPath(); ctx.arc(22 * u, -30 * u, 5.5 * u, 0, Math.PI * 2); ctx.fill();
        ctx.strokeStyle = "#09090b";
        ctx.lineWidth = 1.5 * u;
        ctx.stroke();
        ctx.restore();
      }

      if (this.bubbleAlpha > 0 && this.bubbleText) {
        ctx.save();
        ctx.globalAlpha = Math.min(1, this.bubbleAlpha);
        ctx.font = `700 ${Math.round(10 * u)}px system-ui, sans-serif`;
        const tw = ctx.measureText(this.bubbleText).width + 10 * u;
        ctx.fillStyle = "rgba(12,12,16,0.92)";
        ctx.strokeStyle = "rgba(255,255,255,0.28)";
        ctx.lineWidth = 1.2 * u;
        ctx.beginPath();
        ctx.roundRect(-tw / 2, -46 * u, tw, 16 * u, 8 * u);
        ctx.fill(); ctx.stroke();
        ctx.fillStyle = "#fafafa";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(this.bubbleText, 0, -37.5 * u);
        ctx.restore();
      }

      ctx.restore();
    }
  }

  global.IntrovertCat = IntrovertCat;
})(window);
