/* Letchy Web Audio mechanical sound engine. Synthesized, no audio files. */
(function () {
  "use strict";
  let ctx = null, master = null, noiseBuf = null;
  let on = true; try { on = localStorage.getItem("letchy-sfx") !== "off"; } catch (e) {}
  const counts = { tick: 0, clack: 0, snap: 0 };
  window.__sfxCounts = counts;

  function ac() {
    if (!ctx) {
      const AC = window.AudioContext || window.webkitAudioContext; if (!AC) return null;
      ctx = new AC();
      master = ctx.createGain(); master.gain.value = 0.9;
      const comp = ctx.createDynamicsCompressor();
      comp.threshold.value = -12; comp.ratio.value = 5; comp.attack.value = 0.001; comp.release.value = 0.08;
      master.connect(comp); comp.connect(ctx.destination);
      noiseBuf = ctx.createBuffer(1, Math.floor(ctx.sampleRate * 0.4), ctx.sampleRate);
      const d = noiseBuf.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
    }
    if (ctx.state === "suspended") ctx.resume().catch(() => {});
    return ctx;
  }
  const unlock = () => { if (on) ac(); };
  ["pointerdown", "keydown", "touchstart"].forEach(ev => window.addEventListener(ev, unlock, { capture: true, passive: true }));

  function noise(t, o) {
    const src = ctx.createBufferSource(); src.buffer = noiseBuf;
    const f = ctx.createBiquadFilter(); f.type = o.type || "bandpass"; f.frequency.value = o.freq; f.Q.value = o.q || 1;
    const g = ctx.createGain();
    const atk = o.atk || 0.0008;
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(o.gain, t + atk);
    g.gain.exponentialRampToValueAtTime(0.0001, t + o.dur);
    src.connect(f); f.connect(g); g.connect(master);
    src.start(t, Math.random() * 0.2); src.stop(t + o.dur + 0.02);
  }
  function tone(t, o) {
    const osc = ctx.createOscillator(); osc.type = o.type || "sine";
    osc.frequency.setValueAtTime(o.freq, t);
    if (o.to) osc.frequency.exponentialRampToValueAtTime(o.to, t + o.dur);
    const g = ctx.createGain();
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(o.gain, t + 0.0012);
    g.gain.exponentialRampToValueAtTime(0.0001, t + o.dur);
    osc.connect(g); g.connect(master); osc.start(t); osc.stop(t + o.dur + 0.02);
  }
  const play = fn => { if (!on) return false; const c = ac(); if (!c) return false; try { fn(c.currentTime + 0.002); return true; } catch (e) { return false; } };

  const SFX = {
    get on() { return on; },
    get ctx() { return ctx; },
    toggle() { on = !on; try { localStorage.setItem("letchy-sfx", on ? "on" : "off"); } catch (e) {} if (on) SFX.snap(); return on; },

    /* Vault dial: crisp metallic safe-tumbler ratchet click, one per 1% LTV notch. */
    tick() {
      counts.tick++;
      const v = 0.94 + Math.random() * 0.12;
      play(t => {
        noise(t, { freq: 6100 * v, q: 5.5, dur: 0.011, gain: 0.42 });
        noise(t, { freq: 2600 * v, q: 3.0, dur: 0.016, gain: 0.26 });
        tone(t, { freq: 4200 * v, to: 2900 * v, dur: 0.014, gain: 0.07, type: "triangle" });
        tone(t, { freq: 1350, to: 900, dur: 0.018, gain: 0.10, type: "sine" });
      });
    },
    /* Rune selector: deeper mechanical detent clack. */
    clack() {
      counts.clack++;
      play(t => {
        noise(t, { freq: 900, q: 0.9, dur: 0.045, gain: 0.42, type: "lowpass" });
        tone(t, { freq: 210, to: 95, dur: 0.075, gain: 0.5, type: "sine" });
        noise(t, { freq: 2400, q: 2.0, dur: 0.02, gain: 0.30 });
        noise(t + 0.034, { freq: 1500, q: 1.6, dur: 0.03, gain: 0.26 });
        tone(t + 0.034, { freq: 320, to: 170, dur: 0.05, gain: 0.22, type: "triangle" });
      });
    },
    /* Buttons & toggles: tight precision switch snap. */
    snap() {
      counts.snap++;
      play(t => {
        noise(t, { freq: 3600, q: 2.4, dur: 0.014, gain: 0.34 });
        tone(t, { freq: 2100, to: 1400, dur: 0.012, gain: 0.06, type: "triangle" });
        noise(t + 0.022, { freq: 2300, q: 2.0, dur: 0.014, gain: 0.20 });
      });
    },
    /* Soft hover tick for table rows. */
    hover() {
      play(t => { noise(t, { freq: 6800, q: 6, dur: 0.008, gain: 0.10 }); });
    }
  };
  window.SFX = SFX;

  /* SFX toggle button */
  document.addEventListener("DOMContentLoaded", () => {
    const b = document.getElementById("sfx"); if (!b) return;
    const paint = () => {
      b.classList.toggle("off", !on);
      b.setAttribute("aria-pressed", on ? "true" : "false");
      b.title = on ? "Click sounds on" : "Click sounds off";
    };
    b.addEventListener("click", () => { SFX.toggle(); paint(); });
    paint();
  });
})();
