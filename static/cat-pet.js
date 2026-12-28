/* Introvert Cat Engine — 100% Original Procedural Canvas 2D Sticker Pet (~10 KB)
   4 fur variants · 10 spring-physics states · real-time cursor eye tracking · auto-throttle */
(function (global) {
  const VARIANTS = {
    introvert: { body: "#14141a", innerEar: "#3f3f46", eye: "#fafafa", pupil: "#0c0c10", nose: "#e4e4e7", stripe: null, outline: "#fafafa", cheek: "rgba(255,255,255,0.12)" },
    obsidian:  { body: "#0c0c11", innerEar: "#27272a", eye: "#fbbf24", pupil: "#09090b", nose: "#fda4af", stripe: null, outline: "#ffffff", cheek: "rgba(251,191,36,0.16)" },
    ginger:    { body: "#e87a2e", innerEar: "#fda4af", eye: "#4ade80", pupil: "#0c0c10", nose: "#fb7185", stripe: "#b84f14", outline: "#ffffff", cheek: "rgba(255,220,180,0.22)" },
    snow:      { body: "#f4f4f8", innerEar: "#fda4af", eye: "#38bdf8", pupil: "#0c0c10", nose: "#fb7185", stripe: "#e4e4ec", outline: "#18181b", cheek: "rgba(251,113,133,0.18)" },
  };

  class IntrovertCat {
    constructor(canvas, opts = {}) {
      this.canvas = canvas;
      this.ctx = canvas.getContext("2d");
      this.size = opts.size || 72;
      this.variant = VARIANTS[opts.variant] ? opts.variant : "obsidian";
      this.state = "idle"; // idle | track | peek | click | happy | scroll | loading | sleep | alert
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

      // Spring-smoothed pointer & motion state
      this.targetX = 0; this.targetY = 0;
      this.lookX = 0; this.lookY = 0;
      this.bounce = 0; this.bounceV = 0;
      this.tailPhase = 0;
      this.bubbleText = "";
      this.bubbleAlpha = 0;
      this.stateUntil = 0;
      this.scrollDir = 0;
      this.raf = null;
      this._rect = null;
      this._scrollPauseUntil = 0;

      this._updateRect = () => {
        const r = this.canvas.getBoundingClientRect();
        if (r.width) this._rect = { cx: r.left + r.width / 2, cy: r.top + r.height / 2 };
      };
      this._onMove = (e) => {
        if (this.paused) return;
        if (!this._rect) this._updateRect();
        if (!this._rect) return;
        const dx = (e.clientX - this._rect.cx) / 140;
        const dy = (e.clientY - this._rect.cy) / 140;
        this.targetX = Math.max(-1, Math.min(1, dx));
        this.targetY = Math.max(-1, Math.min(1, dy));
        if (this.state === "sleep") this.wake("idle");
        this.lastActive = performance.now();
      };
      this._onScroll = () => {
        this._scrollPauseUntil = performance.now() + 140;
      };
      this._onEnter = () => {
        this.lastActive = performance.now();
        if (this.state !== "alert" && this.state !== "loading") this.setTempState("happy", 1.1);
      };
      this._onClick = () => {
        this.lastActive = performance.now();
        this.bounceV = 6.5;
        this.setTempState("click", 0.95);
        if (this.soundBubble) {
          const words = ["meow", "purr~", "nya!", "zzz?"];
          this.showBubble(words[Math.floor(Math.random() * 3)]);
        }
      };

      window.addEventListener("pointermove", this._onMove, { passive: true });
      window.addEventListener("resize", this._updateRect, { passive: true });
      window.addEventListener("scroll", this._onScroll, { passive: true });
      canvas.addEventListener("pointerenter", this._onEnter);
      canvas.addEventListener("click", this._onClick);
      this.start();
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
      if (this.state === "idle" || this.state === "sleep") this.setTempState("scroll", 0.65);
    }
    setTempState(st, sec) {
      if (this.state === "alert" || this.state === "loading") return;
      this.state = st;
      this.stateUntil = this.t + sec;
    }
    wake(st = "idle") {
      this.state = st;
      this.lastActive = performance.now();
    }
    showBubble(txt) {
      this.bubbleText = txt;
      this.bubbleAlpha = 1.4;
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
        // Pause drawing briefly during active scroll so 100% frame budget goes to scrolling; cap at 20fps (10fps sleep)
        const minInterval = this.state === "sleep" ? 0.12 : 0.048;
        if (now < this._scrollPauseUntil || rawDt < minInterval) {
          this.raf = requestAnimationFrame(tick);
          return;
        }
        const dt = Math.min(0.08, Math.max(0.001, rawDt));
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
      window.removeEventListener("resize", this._updateRect);
      window.removeEventListener("scroll", this._onScroll);
      this.canvas.removeEventListener("pointerenter", this._onEnter);
      this.canvas.removeEventListener("click", this._onClick);
    }

    update(dt, now) {
      this.t += dt;
      if (this.stateUntil > 0 && this.stateUntil !== Infinity && this.t >= this.stateUntil) {
        this.state = "idle";
        this.stateUntil = 0;
      }
      // Auto-sleep after 90s idle
      if (this.state === "idle" && now - this.lastActive > 90000) {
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
        this.blinkTimer = 2.6 + Math.random() * 3.4;
        this.blinkVal = 1.0;
      }
      if (this.blinkVal > 0) this.blinkVal = Math.max(0, this.blinkVal - dt * 6.5);

      // Ear twitch
      this.earTimer -= dt;
      if (this.earTimer <= 0) {
        this.earTimer = 3.5 + Math.random() * 4.5;
        this.earTwitch = 1.0;
      }
      if (this.earTwitch > 0) this.earTwitch = Math.max(0, this.earTwitch - dt * 5.0);

      // Tail sway speed depends on mood
      const tailRate = this.state === "happy" || this.state === "click" ? 5.2 : this.state === "alert" ? 4.4 : this.state === "sleep" ? 0.9 : 2.1;
      this.tailPhase += dt * tailRate;

      if (this.bubbleAlpha > 0) this.bubbleAlpha = Math.max(0, this.bubbleAlpha - dt * 1.1);
    }

    draw() {
      const ctx = this.ctx;
      const S = this.size;
      const v = VARIANTS[this.variant] || VARIANTS.obsidian;
      ctx.save();
      ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
      ctx.clearRect(0, 0, S, S);

      const u = S / 100;
      const breath = Math.sin(this.t * (this.state === "sleep" ? 1.5 : 2.6)) * 1.4;
      const jumpY = -Math.max(0, this.bounce) * 7.5;
      const sleeping = this.state === "sleep";

      // Soft ground shadow
      ctx.save();
      ctx.beginPath();
      ctx.ellipse(50 * u, 86 * u, (28 - Math.max(0, this.bounce) * 3) * u, 6.5 * u, 0, 0, Math.PI * 2);
      ctx.fillStyle = "rgba(0,0,0,0.34)";
      ctx.fill();
      ctx.restore();

      ctx.translate(50 * u, (56 + breath * 0.45 + jumpY) * u);
      const tilt = this.lookX * 0.085;
      ctx.rotate(tilt);

      // Helper: draw silhouette twice (thick sticker outline first, then fill)
      const drawTailAndBody = (outlinePass) => {
        // Multi-segment Bezier physics tail
        const sway = Math.sin(this.tailPhase) * (sleeping ? 4 : 11);
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(16 * u, 16 * u);
        ctx.bezierCurveTo(
          (34 + sway * 0.3) * u, (16 - sway * 0.2) * u,
          (38 + sway) * u, (-2 - Math.abs(sway) * 0.3) * u,
          (30 + sway * 0.85) * u, (-16 + sway * 0.25) * u
        );
        ctx.lineCap = "round";
        ctx.lineWidth = (outlinePass ? 13 : 7.2) * u;
        ctx.strokeStyle = outlinePass ? v.outline : v.body;
        ctx.stroke();
        ctx.restore();

        // Chubby sitting/curled body
        ctx.beginPath();
        if (sleeping) {
          ctx.ellipse(0, 14 * u, 25 * u, 15 * u, 0, 0, Math.PI * 2);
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
        const headY = sleeping ? 6 : -10;
        const earLift = (this.state === "alert" ? 3.5 : 0) + Math.sin(this.earTwitch * Math.PI) * 2.5;
        ctx.save();
        ctx.translate(this.lookX * 2.5 * u, (headY + this.lookY * 1.6) * u);

        // Left & right ears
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

          // Inner ears
          ctx.fillStyle = v.innerEar;
          ctx.beginPath();
          ctx.moveTo(-16 * u, -8 * u); ctx.lineTo(-18.5 * u, (-21 - earLift * 0.8) * u); ctx.lineTo(-8 * u, -14 * u); ctx.closePath(); ctx.fill();
          ctx.beginPath();
          ctx.moveTo(16 * u, -8 * u); ctx.lineTo(18.5 * u, (-21 - earLift * 0.3) * u); ctx.lineTo(8 * u, -14 * u); ctx.closePath(); ctx.fill();

          // Optional tabby forehead stripes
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
              // Luminous eye + tracking pupil
              ctx.fillStyle = v.eye;
              ctx.beginPath();
              ctx.ellipse(ex * u, eyeY * u, 4.5 * u, 5.2 * u, 0, 0, Math.PI * 2);
              ctx.fill();
              ctx.fillStyle = v.pupil;
              ctx.beginPath();
              ctx.ellipse((ex + this.lookX * 1.7) * u, (eyeY + this.lookY * 1.4) * u, 2.2 * u, 3.3 * u, 0, 0, Math.PI * 2);
              ctx.fill();
              // Eye catchlight
              ctx.fillStyle = "#ffffff";
              ctx.beginPath();
              ctx.arc((ex - 1.3 + this.lookX * 0.6) * u, (eyeY - 1.8) * u, 1.15 * u, 0, Math.PI * 2);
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

          // Contextual accessories!
          if (!sleeping && this.contextMode === "watch") {
            // Mini headphones
            ctx.strokeStyle = "#a1a1aa";
            ctx.lineWidth = 2.4 * u;
            ctx.beginPath();
            ctx.arc(0, -4 * u, 21.5 * u, 1.15 * Math.PI, 1.85 * Math.PI);
            ctx.stroke();
            ctx.fillStyle = "#e4e4e7";
            ctx.beginPath(); ctx.roundRect(-23 * u, -6 * u, 4.5 * u, 11 * u, 2 * u); ctx.fill();
            ctx.beginPath(); ctx.roundRect(18.5 * u, -6 * u, 4.5 * u, 11 * u, 2 * u); ctx.fill();
          } else if (!sleeping && this.contextMode === "read") {
            // Mini reading glasses
            ctx.strokeStyle = "#d4d4d8";
            ctx.lineWidth = 1.6 * u;
            ctx.beginPath(); ctx.arc(-8.5 * u, 0, 6.2 * u, 0, Math.PI * 2); ctx.stroke();
            ctx.beginPath(); ctx.arc(8.5 * u, 0, 6.2 * u, 0, Math.PI * 2); ctx.stroke();
            ctx.beginPath(); ctx.moveTo(-2.3 * u, 0); ctx.lineTo(2.3 * u, 0); ctx.stroke();
          }
        }
        ctx.restore();

        // Front paws (wave on click/happy!)
        if (!sleeping) {
          const pawWave = this.state === "click" ? Math.sin(this.t * 24) * 6 : 0;
          ctx.fillStyle = outlinePass ? v.outline : v.body;
          const r = (outlinePass ? 7.2 : 4.8) * u;
          ctx.beginPath(); ctx.ellipse(-9 * u, (26 - Math.max(0, pawWave)) * u, r, r * 0.72, 0, 0, Math.PI * 2); ctx.fill();
          ctx.beginPath(); ctx.ellipse(9 * u, 26 * u, r, r * 0.72, 0, 0, Math.PI * 2); ctx.fill();
        }
      };

      drawTailAndBody(true);
      drawTailAndBody(false);

      // Yarn ball spinner when loading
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

      // Floating zZz when sleeping
      if (sleeping) {
        const zt = (this.t * 0.8) % 1;
        ctx.save();
        ctx.globalAlpha = Math.sin(zt * Math.PI) * 0.85;
        ctx.font = `700 ${Math.round(11 * u)}px ui-monospace, monospace`;
        ctx.fillStyle = "#d4d4d8";
        ctx.fillText("zZz", (16 + zt * 8) * u, (-14 - zt * 14) * u);
        ctx.restore();
      }

      // Alert glowing dot on bookmark update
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

      // Speech bubble on click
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
