(function () {
"use strict";
const M = window.LETCHY_MARKETS, R = window.LETCHY_RATE, SFX = window.SFX;
let BTC = window.LETCHY_BTC_USD;
const $ = (s, r) => (r || document).querySelector(s);
const $$ = (s, r) => Array.from((r || document).querySelectorAll(s));
const byT = t => M.find(m => m.ticker === String(t || "").toUpperCase()) || M[0];
const PAGE = document.body.dataset.page;
const SCALE = 40; // dial scale: 0–40% LTV, one tick per 1%

const rate = u => u <= R.kink ? R.base + R.slope1 * (u / R.kink) : R.base + R.slope1 + R.slope2 * ((u - R.kink) / (1 - R.kink));
const supplyApy = (u, rf) => rate(u) * u * (1 - rf);
const grp = (n, d) => n.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
const usd = n => { const a = Math.abs(n); if (a >= 1e6) return "$" + (n / 1e6).toFixed(2) + "M"; if (a >= 1e4) return "$" + (n / 1e3).toFixed(1) + "K"; return "$" + grp(n, a >= 100 ? 0 : 2); };
const px = n => n >= 1 ? "$" + grp(n, 2) : n >= 0.01 ? "$" + n.toFixed(4) : "$" + n.toPrecision(4);
const sats = pn => { const s = pn * 1e8; return (s >= 10 ? s.toFixed(2) : s.toPrecision(3)) + " sats"; };
const pct = (n, d) => (n * 100).toFixed(d == null ? 2 : d) + "%";
const amtFmt = n => n >= 1000 ? grp(Math.round(n), 0) : n >= 1 ? grp(n, 2) : n.toFixed(4);
const short = a => a.slice(0, 4) + "…" + a.slice(-4);
const num = s => { const v = parseFloat(String(s).replace(/[^0-9.]/g, "")); return isFinite(v) ? v : 0; };
const chgTxt = c => (c >= 0 ? "+" : "") + c.toFixed(2) + "%";
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

/* ---------- state ---------- */
const KEY = "letchy-desk";
const saved = (() => { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch (e) { return {}; } })();
const st = { wallet: saved.wallet || null, pos: saved.pos || [], sups: saved.sups || [] };
const save = () => { try { localStorage.setItem(KEY, JSON.stringify(st)); } catch (e) {} };
const q = new URLSearchParams(location.search);
let cur = byT(q.get("market") || "ETCHY");
let asset = "WBTC";
let ltvP = Math.round(cur.ltv * 100 * 0.6);   // current LTV in whole %
let collat = 0;
let mode = "borrow", supAsset = "WBTC", supAmt = 0, repayAmt = 0;
const BAL_USD = 2500;
const balance = m => Math.round(BAL_USD / m.priceUsd);
const listeners = [];

/* ---------- live data ---------- */
async function refresh() {
  try {
    const r = await fetch("https://api.dexscreener.com/latest/dex/tokens/" + M.map(m => m.mint).join(","));
    if (!r.ok) throw 0;
    const j = await r.json();
    const pairs = j.pairs || [];
    M.forEach(m => {
      const p = pairs.find(x => x.pairAddress === m.pair);
      if (!p) return;
      m.priceUsd = +p.priceUsd || m.priceUsd; m.priceNative = +p.priceNative || m.priceNative;
      m.mcap = p.marketCap || p.fdv || m.mcap; m.liq = (p.liquidity && p.liquidity.usd) || m.liq;
      m.vol = (p.volume && p.volume.h24) || m.vol; m.chg = p.priceChange && p.priceChange.h24 != null ? p.priceChange.h24 : m.chg;
    });
    const e = byT("ETCHY"); if (e.priceNative) BTC = e.priceUsd / e.priceNative;
    window.__letchyLive = true;
  } catch (e) { window.__letchyLive = false; }
  listeners.forEach(f => f());
}

/* ---------- derived ---------- */
function calc(m, coll, lp, a) {
  const collUsd = coll * m.priceUsd;
  const ltv = lp / 100;
  const borrowUsd = collUsd * ltv;
  const hf = borrowUsd > 0 ? (collUsd * m.lt) / borrowUsd : Infinity;
  const liqPx = coll > 0 && borrowUsd > 0 ? borrowUsd / (coll * m.lt) : m.priceUsd * ltv / m.lt;
  const borrowAmt = a === "WBTC" ? borrowUsd / BTC : borrowUsd;
  return { collUsd, ltv, borrowUsd, hf, liqPx, borrowAmt };
}
const fmtBorrow = (c, a) => a === "WBTC" ? (c.borrowAmt >= 1 ? c.borrowAmt.toFixed(4) : c.borrowAmt.toFixed(c.borrowAmt >= 0.0001 || c.borrowAmt === 0 ? 4 : 6)) : "$" + grp(c.borrowAmt, 2);
function health(hf) {
  if (!isFinite(hf)) return { w: "SAFE", cls: "" };
  if (hf >= 1.5) return { w: "SAFE", cls: "" };
  if (hf >= 1.15) return { w: "WATCH", cls: "warn" };
  return { w: "AT RISK", cls: "warn" };
}

/* ---------- toast / wallet ---------- */
function toast(t) { const el = $("#toast"); if (!el) return; el.textContent = t; el.classList.add("show"); clearTimeout(toast.t); toast.t = setTimeout(() => el.classList.remove("show"), 2200); }
const WALLETS = [["Phantom", "SOLANA", "#AB9FF2", "P"], ["Solflare", "SOLANA", "#FC7227", "S"], ["Backpack", "SOLANA", "#E33E3F", "B"], ["OKX Wallet", "OKX", "#C9CDD6", "O"], ["Xverse", "BITCOIN · SOLANA", "#EE7A30", "X"]];
const openModal = () => $("#modal").classList.add("open");
const closeModal = () => $("#modal").classList.remove("open");
function walletBtn() {
  const b = $("#wallet-btn");
  if (st.wallet) { b.innerHTML = '<span class="dot"></span><span class="mono" style="font-size:13px">' + short(st.wallet) + "</span>"; b.title = "Disconnect"; }
  else { b.textContent = "Connect your wallet"; b.title = ""; }
}
function buildModal() {
  $("#wl").innerHTML = WALLETS.map((w, i) => '<li><button data-w="' + i + '"><span class="ic" style="background:' + w[2] + '">' + w[3] + '</span>' + w[0] + '<span class="ch">' + w[1] + '</span></button></li>').join("");
  $$("#wl button").forEach(b => b.onclick = () => {
    const w = WALLETS[+b.dataset.w];
    const abc = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"; let s = "";
    for (let i = 0; i < 44; i++) s += abc[Math.floor(Math.random() * abc.length)];
    st.wallet = s; save(); closeModal(); walletBtn(); toast(w[0] + " connected · " + short(s));
    listeners.forEach(f => f());
  });
  $("#m-x").onclick = closeModal;
  $("#modal").onclick = e => { if (e.target.id === "modal") closeModal(); };
  document.addEventListener("keydown", e => { if (e.key === "Escape") closeModal(); });
  $("#wallet-btn").onclick = () => { if (!st.wallet) return openModal(); st.wallet = null; save(); walletBtn(); listeners.forEach(f => f()); toast("Wallet disconnected"); };
}

/* global click sounds for buttons */
document.addEventListener("pointerdown", e => {
  const t = e.target; if (!(t instanceof Element)) return;
  if (t.closest("#sfx") || t.closest(".dialwrap") || t.closest(".slider") || t.closest(".rune")) return;
  if (t.closest("#pads button") || t.closest("#asset button") || t.closest("#sasset button") || t.closest("#modes button") || t.closest(".wallet") || t.closest(".cta") || t.closest(".keycap") || t.closest("#go") || t.closest(".wl button") || t.closest(".mx") || t.closest(".pos .x")) SFX.snap();
}, true);

/* ---------- rune strip ---------- */
function runes() {
  const el = $("#runes"); if (!el) return;
  el.innerHTML = M.map(m => '<button class="rune' + (m === cur ? " on" : "") + '" data-t="' + m.ticker + '"><b>$' + m.ticker + '</b><span class="r2"><span>' + px(m.priceUsd) + '</span><span class="' + (m.chg >= 0 ? "up" : "dn") + '">' + chgTxt(m.chg) + '</span></span></button>').join("");
  $$(".rune", el).forEach(b => b.onclick = () => { const m = byT(b.dataset.t); if (m === cur) return; SFX.clack(); select(m); });
}
function select(m) {
  const frac = cur.ltv ? ltvP / (cur.ltv * 100) : 0.6;
  cur = m;
  ltvP = Math.min(Math.round(m.ltv * 100), Math.max(1, Math.round(frac * m.ltv * 100)));
  collat = Math.round(balance(m) * 0.5);
  history.replaceState(null, "", location.pathname + "?market=" + m.ticker + location.hash);
  renderAll();
}

/* ---------- vault dial ---------- */
const A0 = -140, SWEEP = 280; // degrees, 0 at 12 o'clock, clockwise positive
const ang = p => A0 + SWEEP * (p / SCALE);
const pt = (cx, cy, r, a) => { const t = a * Math.PI / 180; return [cx + r * Math.sin(t), cy - r * Math.cos(t)]; };
function arcPath(cx, cy, r, a1, a2) {
  const [x1, y1] = pt(cx, cy, r, a1), [x2, y2] = pt(cx, cy, r, a2);
  const large = Math.abs(a2 - a1) > 180 ? 1 : 0;
  return "M" + x1.toFixed(2) + " " + y1.toFixed(2) + " A" + r + " " + r + " 0 " + large + " 1 " + x2.toFixed(2) + " " + y2.toFixed(2);
}
function dialBase(uid) {
  const cx = 160, cy = 160; let s = "";
  s += '<defs>' +
    '<radialGradient id="bz' + uid + '" cx="38%" cy="30%" r="80%"><stop offset="0" stop-color="#343943"/><stop offset=".45" stop-color="#1E2128"/><stop offset="1" stop-color="#0E1013"/></radialGradient>' +
    '<radialGradient id="fc' + uid + '" cx="50%" cy="42%" r="62%"><stop offset="0" stop-color="#15181D"/><stop offset=".8" stop-color="#0D0F12"/><stop offset="1" stop-color="#090A0C"/></radialGradient>' +
    '<linearGradient id="rg' + uid + '" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3A3F49"/><stop offset=".5" stop-color="#1A1D22"/><stop offset="1" stop-color="#2A2E36"/></linearGradient>' +
    '<linearGradient id="kn' + uid + '" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#454B56"/><stop offset=".5" stop-color="#23272E"/><stop offset="1" stop-color="#3A3F49"/></linearGradient>' +
    '<filter id="gl' + uid + '" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="3.2" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter>' +
    '<filter id="ds' + uid + '" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#000" flood-opacity=".65"/></filter>' +
    '</defs>';
  // outer shadow disc
  s += '<circle cx="160" cy="160" r="156" fill="#0C0D10" filter="url(#ds' + uid + ')"/>';
  // knurled grip ring
  s += '<circle cx="160" cy="160" r="155" fill="url(#kn' + uid + ')"/>';
  for (let i = 0; i < 120; i++) {
    const a = i * 3; const [x1, y1] = pt(cx, cy, 148.5, a), [x2, y2] = pt(cx, cy, 155, a);
    s += '<line x1="' + x1.toFixed(2) + '" y1="' + y1.toFixed(2) + '" x2="' + x2.toFixed(2) + '" y2="' + y2.toFixed(2) + '" stroke="' + (i % 2 ? "rgba(0,0,0,.55)" : "rgba(255,255,255,.10)") + '" stroke-width="1"/>';
  }
  s += '<circle cx="160" cy="160" r="147.5" fill="none" stroke="rgba(0,0,0,.7)" stroke-width="1.5"/>';
  // machined face ring (brushed)
  s += '<circle cx="160" cy="160" r="146.5" fill="url(#bz' + uid + ')"/>';
  for (let i = 0; i < 90; i++) {
    const a = i * 4 + 1.3; const [x1, y1] = pt(cx, cy, 122, a), [x2, y2] = pt(cx, cy, 146, a);
    s += '<line x1="' + x1.toFixed(2) + '" y1="' + y1.toFixed(2) + '" x2="' + x2.toFixed(2) + '" y2="' + y2.toFixed(2) + '" stroke="rgba(255,255,255,.025)" stroke-width=".8"/>';
  }
  s += '<circle cx="160" cy="160" r="146" fill="none" stroke="rgba(255,255,255,.10)" stroke-width="1"/>';
  // recessed inner face
  s += '<circle cx="160" cy="160" r="112" fill="#07080A"/>';
  s += '<circle cx="160" cy="160" r="110.5" fill="url(#fc' + uid + ')" stroke="rgba(255,255,255,.05)"/>';
  s += '<path d="' + arcPath(cx, cy, 111, 200, 340) + '" fill="none" stroke="rgba(0,0,0,.8)" stroke-width="2"/>';
  return s;
}
function drawDial(wrap) {
  if (!wrap) return; const svg = $("svg", wrap); if (!svg) return;
  const uid = wrap.id, cx = 160, cy = 160, m = cur, maxP = Math.round(m.ltv * 100);
  let s = dialBase(uid);
  // track arc
  s += '<path d="' + arcPath(cx, cy, 129, A0, A0 + SWEEP) + '" fill="none" stroke="#1B1E24" stroke-width="3" stroke-linecap="round"/>';
  // ticks: 0..40
  for (let p = 0; p <= SCALE; p++) {
    const a = ang(p), major = p % 5 === 0, locked = p > maxP;
    const r1 = major ? 134 : 137, r2 = 143;
    const [x1, y1] = pt(cx, cy, r1, a), [x2, y2] = pt(cx, cy, r2, a);
    const col = locked ? "rgba(255,255,255,.07)" : p <= ltvP ? (major ? "#FDBA74" : "rgba(249,115,22,.75)") : (major ? "rgba(244,245,247,.75)" : "rgba(244,245,247,.28)");
    s += '<line x1="' + x1.toFixed(2) + '" y1="' + y1.toFixed(2) + '" x2="' + x2.toFixed(2) + '" y2="' + y2.toFixed(2) + '" stroke="' + col + '" stroke-width="' + (major ? 1.8 : 1.1) + '" stroke-linecap="round"/>';
    if (major) {
      const [lx, ly] = pt(cx, cy, 106, a);
      s += '<text x="' + lx.toFixed(2) + '" y="' + (ly + 3.4).toFixed(2) + '" text-anchor="middle" font-family="JetBrains Mono, monospace" font-size="9.5" fill="' + (locked ? "rgba(142,149,162,.28)" : p <= ltvP ? "rgba(253,186,116,.9)" : "rgba(142,149,162,.8)") + '">' + p + '</text>';
    }
  }
  // max LTV marker
  {
    const a = ang(maxP); const [x1, y1] = pt(cx, cy, 133, a), [x2, y2] = pt(cx, cy, 146, a);
    s += '<line x1="' + x1.toFixed(2) + '" y1="' + y1.toFixed(2) + '" x2="' + x2.toFixed(2) + '" y2="' + y2.toFixed(2) + '" stroke="#F97316" stroke-width="2" stroke-linecap="round" opacity=".55"/>';
  }
  // glowing orange arc
  if (ltvP > 0) {
    s += '<path d="' + arcPath(cx, cy, 129, A0, ang(ltvP)) + '" fill="none" stroke="#F97316" stroke-width="3.5" stroke-linecap="round" filter="url(#gl' + uid + ')"/>';
  }
  // handle (machined pointer on the ring)
  {
    const a = ang(ltvP);
    const [hx, hy] = pt(cx, cy, 129, a);
    s += '<g transform="rotate(' + a.toFixed(2) + ' ' + hx.toFixed(2) + ' ' + hy.toFixed(2) + ')">';
    s += '<circle cx="' + hx.toFixed(2) + '" cy="' + hy.toFixed(2) + '" r="11" fill="#0A0B0D" opacity=".55"/>';
    s += '<circle cx="' + hx.toFixed(2) + '" cy="' + (hy - 0.5).toFixed(2) + '" r="9.5" fill="url(#kn' + uid + ')" stroke="rgba(255,255,255,.28)" stroke-width="1"/>';
    s += '<circle cx="' + hx.toFixed(2) + '" cy="' + (hy - 0.5).toFixed(2) + '" r="3.4" fill="#F97316"/>';
    s += '</g>';
    // index line from handle inward
    const [ix1, iy1] = pt(cx, cy, 118, a), [ix2, iy2] = pt(cx, cy, 113.5, a);
    s += '<line x1="' + ix1.toFixed(2) + '" y1="' + iy1.toFixed(2) + '" x2="' + ix2.toFixed(2) + '" y2="' + iy2.toFixed(2) + '" stroke="#F97316" stroke-width="2" stroke-linecap="round"/>';
  }
  // fixed index mark at the gap bottom: scale caption in gap
  svg.innerHTML = s;
}
function setLtv(p, silent) {
  const maxP = Math.round(cur.ltv * 100);
  p = Math.max(0, Math.min(maxP, Math.round(p)));
  if (p !== ltvP) { ltvP = p; if (!silent) SFX.tick(); renderAll(); }
}
function wireDial(wrap) {
  if (!wrap) return;
  let drag = false;
  const fromEvent = e => {
    const r = wrap.getBoundingClientRect();
    const x = e.clientX - (r.left + r.width / 2), y = e.clientY - (r.top + r.height / 2);
    let a = Math.atan2(x, -y) * 180 / Math.PI; // -180..180
    let d = a - A0; if (d < -180) d += 360;
    if (d < 0) d = d > -((360 - SWEEP) / 2) ? 0 : SWEEP;
    if (d > SWEEP) d = d < SWEEP + (360 - SWEEP) / 2 ? SWEEP : 0;
    return d / SWEEP * SCALE;
  };
  wrap.addEventListener("pointerdown", e => { drag = true; wrap.setPointerCapture(e.pointerId); setLtv(fromEvent(e)); e.preventDefault(); });
  wrap.addEventListener("pointermove", e => { if (drag) setLtv(fromEvent(e)); });
  wrap.addEventListener("pointerup", () => drag = false);
  wrap.addEventListener("pointercancel", () => drag = false);
  wrap.addEventListener("keydown", e => {
    if (e.key === "ArrowRight" || e.key === "ArrowUp") { setLtv(ltvP + 1); e.preventDefault(); }
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") { setLtv(ltvP - 1); e.preventDefault(); }
  });
}
function drawSlider() {
  const sl = $("#slider"); if (!sl) return;
  const maxP = Math.round(cur.ltv * 100);
  const X = p => "calc(16px + (100% - 32px) * " + (p / maxP).toFixed(4) + ")";
  $("#sl-fl").style.width = "calc((100% - 32px) * " + (ltvP / maxP).toFixed(4) + ")";
  $("#sl-th").style.left = X(ltvP);
  let n = "";
  for (let p = 0; p <= maxP; p++) n += '<i class="' + (p % 5 === 0 ? "maj" : "") + '" style="left:' + X(p) + '"></i>';
  [0, 0.5, 1].forEach(f => { const p = Math.round(maxP * f); n += '<span style="left:' + X(p) + '">' + (f === 1 ? "MAX " : "") + p + '%</span>'; });
  $("#sl-nt").innerHTML = n;
  let sc = '';
  const ss = $("#sl-scale"); if (ss) ss.innerHTML = sc;
}
function wireSlider() {
  const sl = $("#slider"); if (!sl) return;
  let drag = false;
  const f = e => { const r = sl.getBoundingClientRect(); setLtv((e.clientX - r.left - 16) / (r.width - 32) * Math.round(cur.ltv * 100)); };
  sl.addEventListener("pointerdown", e => { drag = true; sl.setPointerCapture(e.pointerId); f(e); });
  sl.addEventListener("pointermove", e => { if (drag) f(e); });
  sl.addEventListener("pointerup", () => drag = false);
  sl.addEventListener("keydown", e => {
    if (e.key === "ArrowRight" || e.key === "ArrowUp") { setLtv(ltvP + 1); e.preventDefault(); }
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") { setLtv(ltvP - 1); e.preventDefault(); }
  });
}
function leds(el, hf) {
  if (!el) return;
  const n = !isFinite(hf) ? 16 : Math.max(ltvP > 0 || hf < 16 ? 1 : 0, Math.min(16, Math.round((Math.min(hf, 3) / 3) * 16)));
  const cls = hf >= 1.5 ? "g" : hf >= 1.15 ? "a" : "r";
  let h = ""; for (let i = 0; i < 16; i++) h += '<i class="' + (i < n ? cls : "") + '"></i>';
  el.innerHTML = h;
}
const hfWord = hf => !isFinite(hf) ? "SAFE" : hf >= 1.5 ? "SAFE" : hf >= 1.15 ? "MODERATE" : hf >= 1 ? "AT RISK" : "LIQUIDATABLE";
const hfColor = hf => !isFinite(hf) || hf >= 1.5 ? "#5BE07C" : hf >= 1.15 ? "#FFC35A" : "#FF6B5A";

/* ---------- dial center readout ---------- */
function centerOut(c) {
  const h = health(c.hf);
  $$('[data-o="amt"]').forEach(e => e.textContent = fmtBorrow(c, asset));
  $$('[data-o="unit"]').forEach(e => { e.textContent = asset; e.style.display = asset === "WBTC" ? "" : "none"; });
  $$('[data-o="at"]').forEach(e => e.textContent = "at " + ltvP + "% LTV");
  $$('[data-o="badge"]').forEach(e => { e.className = "badge " + h.cls; e.querySelector("span").textContent = h.w + (isFinite(c.hf) ? " · " + c.hf.toFixed(2) + "x" : ""); });
  $$('[data-o="ltv"]').forEach(e => e.textContent = ltvP + "%");
  $$('[data-o="maxltv"]').forEach(e => e.textContent = Math.round(cur.ltv * 100) + "%");
}

/* ---------- flow diagram ---------- */
function flow() {
  const svg = $("#flow"); if (!svg) return;
  const F = 'font-family="Space Grotesk, sans-serif"', FM = 'font-family="JetBrains Mono, monospace"';
  let s = '<defs><linearGradient id="fg1" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1B1E25"/><stop offset="1" stop-color="#101216"/></linearGradient>' +
    '<linearGradient id="fg2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#343943"/><stop offset="1" stop-color="#171A1F"/></linearGradient>' +
    '<marker id="ah" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M1 1 L8 5 L1 9" fill="none" stroke="#F97316" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></marker></defs>';
  const card = (x, n, title, sub) => {
    let o = '<rect x="' + x + '" y="24" width="280" height="236" rx="18" fill="url(#fg1)" stroke="rgba(255,255,255,.08)"/>';
    o += '<circle cx="' + (x + 30) + '" cy="52" r="13" fill="#0B0C0F" stroke="rgba(249,115,22,.5)"/><text x="' + (x + 30) + '" y="56.5" text-anchor="middle" ' + FM + ' font-size="12" fill="#F97316">' + n + '</text>';
    o += '<text x="' + (x + 52) + '" y="58" ' + F + ' font-size="17" font-weight="600" fill="#F4F5F7">' + title + '</text>';
    o += '<text x="' + (x + 140) + '" y="244" text-anchor="middle" ' + F + ' font-size="13" fill="#8E95A2">' + sub + '</text>';
    return o;
  };
  // connectors
  s += '<line x1="292" y1="140" x2="344" y2="140" stroke="#F97316" stroke-width="1.6" stroke-dasharray="3 4" marker-end="url(#ah)"/>';
  s += '<line x1="640" y1="140" x2="692" y2="140" stroke="#F97316" stroke-width="1.6" stroke-dasharray="3 4" marker-end="url(#ah)"/>';
  // step 1: rune token dropping into a vault slot
  s += card(8, 1, "Lock Rune", "Your graduated Runes move into your vault.");
  s += '<g transform="translate(148 84)"><circle cx="0" cy="18" r="30" fill="url(#fg2)" stroke="rgba(255,255,255,.16)"/><circle cx="0" cy="18" r="22" fill="none" stroke="rgba(255,255,255,.08)" stroke-dasharray="2 3"/>' +
    '<rect x="-11" y="22" width="22" height="3.4" rx="1.1" fill="#F4F5F7"/><rect x="-7.5" y="16.5" width="15" height="3.4" rx="1.1" fill="#F4F5F7"/><rect x="-4" y="11" width="8" height="3.4" rx="1.1" fill="#F97316"/></g>';
  s += '<line x1="148" y1="140" x2="148" y2="166" stroke="rgba(249,115,22,.7)" stroke-width="1.4" marker-end="url(#ah)"/>';
  s += '<path d="M96 176 H200 L192 206 H104 Z" fill="#0B0C0F" stroke="rgba(255,255,255,.14)"/>';
  s += '<rect x="112" y="172" width="72" height="6" rx="3" fill="#1C1F26" stroke="rgba(255,255,255,.1)"/>';
  // step 2: isolated vault door
  s += card(352, 2, "Isolated Vault", "One vault per Rune. Debt stays inside it.");
  s += '<circle cx="492" cy="146" r="62" fill="url(#fg2)" stroke="rgba(255,255,255,.14)"/>';
  s += '<circle cx="492" cy="146" r="52" fill="#0D0F12" stroke="rgba(255,255,255,.08)"/>';
  for (let i = 0; i < 36; i++) { const a = i * 10; const r1 = i % 3 === 0 ? 42 : 45; const [x1, y1] = pt(492, 146, r1, a), [x2, y2] = pt(492, 146, 48, a); s += '<line x1="' + x1.toFixed(1) + '" y1="' + y1.toFixed(1) + '" x2="' + x2.toFixed(1) + '" y2="' + y2.toFixed(1) + '" stroke="' + (i <= 14 ? "rgba(249,115,22,.8)" : "rgba(255,255,255,.22)") + '" stroke-width="' + (i % 3 === 0 ? 1.6 : 1) + '"/>'; }
  s += '<path d="' + arcPath(492, 146, 36, 0, 140) + '" fill="none" stroke="#F97316" stroke-width="2.5" stroke-linecap="round"/>';
  s += '<circle cx="492" cy="146" r="27" fill="#111317" stroke="rgba(255,255,255,.08)"/>';
  s += '<rect x="483" y="150" width="18" height="3" rx="1" fill="#F4F5F7"/><rect x="486" y="145" width="12" height="3" rx="1" fill="#F4F5F7"/><rect x="489" y="140" width="6" height="3" rx="1" fill="#F97316"/>';
  [30, 150, 270].forEach(a => { const [x, y] = pt(492, 146, 57, a); s += '<circle cx="' + x.toFixed(1) + '" cy="' + y.toFixed(1) + '" r="4" fill="#23272E" stroke="rgba(255,255,255,.2)"/>'; });
  // step 3: pull WBTC / USDC
  s += card(696, 3, "Pull WBTC / USDC", "Borrow up to the vault's max LTV.");
  s += '<g transform="translate(760 108)"><rect x="0" y="0" width="152" height="46" rx="12" fill="#0B0C0F" stroke="rgba(255,255,255,.12)"/><circle cx="24" cy="23" r="13" fill="#F7931A"/><text x="24" y="28" text-anchor="middle" ' + F + ' font-size="15" font-weight="700" fill="#0B0C0F">₿</text><text x="48" y="28" ' + FM + ' font-size="14" fill="#F4F5F7">WBTC</text></g>';
  s += '<g transform="translate(760 164)"><rect x="0" y="0" width="152" height="46" rx="12" fill="#0B0C0F" stroke="rgba(255,255,255,.12)"/><circle cx="24" cy="23" r="13" fill="#2775CA"/><text x="24" y="28" text-anchor="middle" ' + F + ' font-size="15" font-weight="700" fill="#F4F5F7">$</text><text x="48" y="28" ' + FM + ' font-size="14" fill="#F4F5F7">USDC</text></g>';
  s += '<path d="M726 131 H744" stroke="rgba(255,255,255,.18)" stroke-width="1.4"/><path d="M726 187 H744" stroke="rgba(255,255,255,.18)" stroke-width="1.4"/><path d="M726 131 V187" stroke="rgba(255,255,255,.18)" stroke-width="1.4"/>';
  // isolation row: five separate vaults, callouts
  const names = M.map(m => m.ticker);
  s += '<line x1="8" y1="292" x2="976" y2="292" stroke="rgba(255,255,255,.06)"/>';
  names.forEach((t, i) => {
    const x = 8 + i * 196;
    s += '<rect x="' + x + '" y="318" width="180" height="64" rx="12" fill="#0D0F12" stroke="rgba(255,255,255,.08)"/>';
    s += '<rect x="' + (x + 14) + '" y="334" width="32" height="32" rx="8" fill="#161920" stroke="rgba(249,115,22,.35)"/>';
    s += '<circle cx="' + (x + 30) + '" cy="350" r="7" fill="none" stroke="#F97316" stroke-width="1.6"/><circle cx="' + (x + 30) + '" cy="350" r="2" fill="#F97316"/>';
    s += '<text x="' + (x + 56) + '" y="346" ' + F + ' font-size="13.5" font-weight="600" fill="#F4F5F7">$' + t + '</text>';
    const m = M[i];
    s += '<text x="' + (x + 56) + '" y="363" ' + FM + ' font-size="10.5" fill="#8E95A2">LTV ' + Math.round(m.ltv * 100) + '% · LT ' + Math.round(m.lt * 100) + '%</text>';
    if (i < 4) { const bx = x + 180; s += '<line x1="' + (bx + 4) + '" y1="350" x2="' + (bx + 12) + '" y2="350" stroke="rgba(255,255,255,.14)" stroke-width="1.2" stroke-dasharray="2 2"/>'; }
  });
  s += '<text x="8" y="306" ' + F + ' font-size="13" fill="#F97316">Each Rune has its own cap, oracle and liquidation threshold, so one pool can never drain another.</text>';
  svg.innerHTML = s;
}

/* ---------- home ---------- */
function home() {
  collat = Math.round(balance(cur) * 0.5);
  const inp = $("#c-amt");
  inp.addEventListener("input", () => { collat = num(inp.value); renderAll(true); });
  inp.addEventListener("blur", () => renderAll());
  $$("#pads button").forEach(b => b.onclick = () => { collat = Math.round(balance(cur) * +b.dataset.p); renderAll(); });
  $$("#asset button").forEach(b => b.onclick = () => { asset = b.dataset.a; renderAll(); });
  wireDial($("#dial")); wireSlider();
  listeners.push(() => { if (document.activeElement !== inp) renderAll(); else renderAll(true); });
  flow();
  renderAll = homeRender;
  homeRender();
}
function homeRender(typing) {
  const m = cur, c = calc(m, collat, ltvP, asset);
  runes();
  drawDial($("#dial")); drawSlider(); centerOut(c);
  const inp = $("#c-amt");
  if (!typing) inp.value = amtFmt(collat);
  $("#c-usd").textContent = usd(c.collUsd);
  $("#c-unit").textContent = m.ticker;
  $("#c-bal").textContent = "Balance " + amtFmt(balance(m)) + " " + m.ticker;
  $$("#asset button").forEach(b => b.classList.toggle("on", b.dataset.a === asset));
  $("#r-liq").textContent = ltvP > 0 ? px(c.liqPx) : "—";
  $("#r-drop").textContent = ltvP > 0 ? "−" + ((1 - c.liqPx / m.priceUsd) * 100).toFixed(1) + "%" : "";
  $("#r-apr").textContent = pct(rate(m.util));
  $("#r-max").textContent = pct(m.ltv, 0) + " / " + pct(m.lt, 0);
  $("#r-pool").textContent = usd(m.liq);
  $("#o-tk").textContent = "$" + m.ticker;
  $("#o-px").textContent = px(m.priceUsd);
  $("#o-sats").textContent = sats(m.priceNative);
  leds($("#o-leds"), c.hf);
  $("#o-hf").textContent = isFinite(c.hf) ? c.hf.toFixed(2) : "∞";
  $("#o-hfw").textContent = hfWord(c.hf); $("#o-hfw").style.color = hfColor(c.hf);
  $("#open-vault").href = "/app?market=" + m.ticker;
  table();
}
function table() {
  const tb = $("#vt"); if (!tb) return;
  tb.innerHTML = M.map(m => '<tr data-t="' + m.ticker + '"><td><div class="rn"><div class="gl">' + m.ticker.slice(0, 2) + '</div><div><b>$' + m.ticker + '</b><span>' + esc(m.name) + '</span></div></div></td>' +
    '<td>' + px(m.priceUsd) + '</td><td class="' + (m.chg >= 0 ? "up" : "dn") + '">' + chgTxt(m.chg) + '</td><td>' + usd(m.mcap) + '</td><td>' + usd(m.liq) + '</td><td>' + pct(m.ltv, 0) + '</td><td>' + pct(rate(m.util)) + '</td>' +
    '<td><a class="act" href="/app?market=' + m.ticker + '">Open vault →</a></td></tr>').join("");
  $$("tr", tb).forEach(tr => {
    tr.addEventListener("pointerenter", () => SFX.hover());
    tr.addEventListener("click", e => { if (!e.target.closest("a")) { SFX.clack(); location.href = "/app?market=" + tr.dataset.t; } else SFX.snap(); });
  });
  const lv = $("#live"); if (lv) lv.innerHTML = '<i></i>' + (window.__letchyLive ? "Live · DexScreener" : "DexScreener");
}

/* ---------- app ---------- */
const posOf = m => st.pos.find(p => p.t === m.ticker);
function posCalc(m) {
  const p = posOf(m); if (!p) return calc(m, 0, 0, asset);
  const collUsd = p.coll * m.priceUsd, debtUsd = p.debtUsd;
  const hf = debtUsd > 0 ? collUsd * m.lt / debtUsd : Infinity;
  return { collUsd, ltv: collUsd ? debtUsd / collUsd : 0, borrowUsd: debtUsd, hf, liqPx: p.coll && debtUsd ? debtUsd / (p.coll * m.lt) : 0, borrowAmt: p.asset === "WBTC" ? debtUsd / BTC : debtUsd };
}
function appInit() {
  collat = Math.round(balance(cur) * 0.5);
  $$("#modes button").forEach(b => b.onclick = () => { mode = b.dataset.m; $$("#modes button").forEach(x => x.classList.toggle("on", x === b)); renderAll(); });
  listeners.push(() => renderAll(true));
  renderAll = appRender;
  renderAll();
}
function paneHTML() {
  const m = cur, p = posOf(m), need = !st.wallet;
  const go = label => '<button class="cta" id="go">' + (need ? "Connect your wallet" : label) + '</button>';
  if (mode === "borrow") {
    return '<div><div class="lblrow"><span class="l">Collateral</span><span class="r">' + (st.wallet ? "Balance " + amtFmt(balance(m)) + " " + m.ticker : "$" + m.ticker + " vault") + '</span></div>' +
      '<div class="inp"><input id="c-amt" inputmode="decimal" autocomplete="off" spellcheck="false" value="' + amtFmt(collat) + '"><span class="usd" id="c-usd"></span><span class="u">' + m.ticker + '</span></div>' +
      '<div class="pads" id="pads"><button data-p="0.25">25%</button><button data-p="0.5">50%</button><button data-p="0.75">75%</button><button data-p="1">MAX</button></div></div>' +
      '<div class="oled disp adisp"><div class="otop"><span class="otk">You borrow</span><span class="opx"><b>$' + m.ticker + '</b><i>·</i><span>' + px(m.priceUsd) + '</span></span></div>' +
      '<div class="omid row2"><div><div class="big"><span data-o="amt">—</span><small data-o="unit">WBTC</small></div><div class="at" data-o="at">—</div></div>' +
      '<div class="mini"><div><span>Collateral value</span><b id="b-cv">—</b></div><div><span>Liquidation price</span><b id="b-lq">—</b></div></div></div></div>' +
      '<div class="ctl fader"><div class="ctlh"><span class="l">LTV fader</span><span class="v"><em data-o="ltv">—</em> <span class="sep">/ max</span> <span data-o="maxltv">—</span></span></div>' +
      '<div class="slider" id="slider" role="slider" aria-label="LTV fader" tabindex="0"><div class="slot"></div><div class="fl" id="sl-fl"></div><div class="ticks" id="sl-nt"></div><div class="cap" id="sl-th"></div></div></div>' +
      '<div class="assetrow"><span class="l">Borrow asset</span><div class="rock" id="asset"><button data-a="WBTC"><i></i>WBTC</button><span class="rsep">|</span><button data-a="USDC"><i></i>USDC</button></div></div>' +
      go("Open Vault") + '<div class="msg" id="msg">' + (need ? "" : "Signed in your wallet · isolated $" + m.ticker + " vault") + '</div>';
  }
  if (mode === "supply") {
    const apy = supplyApy(m.util, m.reserve);
    const supplied = st.sups.filter(s => s.a === supAsset && s.t === m.ticker).reduce((a, s) => a + s.amt, 0);
    return '<div><div class="lblrow"><span class="l">Supply asset</span><span class="r">$' + m.ticker + ' vault pool</span></div>' +
      '<div class="rock wide" id="sasset" style="margin-bottom:18px"><button data-a="WBTC" class="' + (supAsset === "WBTC" ? "on" : "") + '"><i></i>WBTC</button><span class="rsep">|</span><button data-a="USDC" class="' + (supAsset === "USDC" ? "on" : "") + '"><i></i>USDC</button></div>' +
      '<div class="inp"><input id="s-amt" inputmode="decimal" autocomplete="off" placeholder="0.00" value="' + (supAmt ? supAmt : "") + '"><span class="u">' + supAsset + '</span></div></div>' +
      '<div class="rows srows"><div class="row"><span>Supply APY</span><b style="color:#22C55E">' + pct(apy) + '</b></div><div class="row"><span>Borrow APR</span><b>' + pct(rate(m.util)) + '</b></div><div class="row"><span>Utilization</span><b>' + pct(m.util, 0) + '</b></div><div class="row"><span>Your supply</span><b>' + (supAsset === "WBTC" ? supplied.toFixed(5) + " WBTC" : "$" + grp(supplied, 2)) + '</b></div></div>' +
      go("Supply " + supAsset) + '<div class="msg">Suppliers earn borrower interest from the isolated $' + m.ticker + ' vault pool.</div>';
  }
  const pc = posCalc(m), pa = p ? p.asset : asset;
  const debt = p ? (pa === "WBTC" ? p.debtUsd / BTC : p.debtUsd) : 0;
  return '<div><div class="lblrow"><span class="l">Repay</span><span class="r">' + (p && p.debtUsd ? "Debt " + (pa === "WBTC" ? debt.toFixed(6) + " WBTC" : "$" + grp(debt, 2)) : "No debt") + '</span></div>' +
    '<div class="inp"><input id="r-amt" inputmode="decimal" autocomplete="off" placeholder="0.00" value="' + (repayAmt ? repayAmt : "") + '"><span class="u">' + pa + '</span></div>' +
    '<div class="pads" id="rpads"><button data-r="0.25">25%</button><button data-r="0.5">50%</button><button data-r="0.75">75%</button><button data-r="1">MAX</button></div></div>' +
    '<div class="rows srows"><div class="row"><span>Collateral</span><b>' + (p ? amtFmt(p.coll) + " " + m.ticker : "—") + '</b></div><div class="row"><span>Debt</span><b>' + (p && p.debtUsd ? "$" + grp(p.debtUsd, 2) : "—") + '</b></div><div class="row"><span>Health factor</span><b>' + (p && isFinite(pc.hf) ? pc.hf.toFixed(2) : "—") + '</b></div><div class="row"><span>Liquidation Price</span><b>' + (p && pc.liqPx ? px(pc.liqPx) : "—") + '</b></div></div>' +
    go("Repay") + '<div class="msg">' + (p && p.debtUsd ? "Repaying raises your health factor and lowers the liquidation price." : "Open a vault in Borrow to create a position.") + '</div>';
}
function appRender(keepPane) {
  runes();
  const pe = $("#pane");
  const active = document.activeElement;
  const typing = keepPane && active && pe.contains(active) && active.tagName === "INPUT";
  const key = [mode, cur.ticker, !!st.wallet, asset, supAsset, mode === "borrow" ? collat : "", st.pos.length, st.sups.length].join("|");
  if (!typing && (paneKey !== key || !pe.firstChild)) { pe.innerHTML = paneHTML(); wirePane(); paneKey = key; }
  if (mode === "borrow") {
    const c = calc(cur, collat, ltvP, asset);
    drawDial($("#dial")); drawSlider(); centerOut(c);
    $$("#asset button").forEach(b => b.classList.toggle("on", b.dataset.a === asset));
    const cv = $("#b-cv"); if (cv) cv.textContent = usd(c.collUsd);
    const lq = $("#b-lq"); if (lq) lq.textContent = ltvP > 0 ? px(c.liqPx) : "—";
    const cu = $("#c-usd"); if (cu) cu.textContent = usd(c.collUsd);
  }
  side();
}
function wirePane() {
  const m = cur;
  const inp = $("#c-amt");
  if (inp) { inp.addEventListener("input", () => { collat = num(inp.value); renderAll(true); }); inp.addEventListener("blur", () => renderAll()); }
  $$("#pads button").forEach(b => b.onclick = () => { collat = Math.round(balance(m) * +b.dataset.p); renderAll(); });
  $$("#asset button").forEach(b => b.onclick = () => { asset = b.dataset.a; renderAll(); });
  $$("#sasset button").forEach(b => b.onclick = () => { supAsset = b.dataset.a; renderAll(); });
  wireDial($("#dial")); wireSlider();
  const si = $("#s-amt"); if (si) si.addEventListener("input", () => { supAmt = num(si.value); });
  const ri = $("#r-amt"); if (ri) ri.addEventListener("input", () => { repayAmt = num(ri.value); });
  $$("#rpads button").forEach(b => b.onclick = () => { const p = posOf(m); if (!p) return; const d = p.asset === "WBTC" ? p.debtUsd / BTC : p.debtUsd; repayAmt = +(d * +b.dataset.r).toFixed(pa6(p)); renderAll(); });
  const go = $("#go"); if (go) go.onclick = () => {
    if (!st.wallet) return openModal();
    if (mode === "borrow") {
      const c = calc(m, collat, ltvP, asset); if (!(collat > 0) || !(c.borrowUsd > 0)) return toast("Enter collateral and set the LTV fader");
      let p = posOf(m); if (!p) { p = { t: m.ticker, coll: 0, debtUsd: 0, asset }; st.pos.push(p); }
      p.coll += collat; p.debtUsd += c.borrowUsd; p.asset = asset; save(); toast("Vault opened · borrowed " + fmtBorrow(c, asset) + (asset === "USDC" ? " USDC" : " WBTC"));
    } else if (mode === "supply") {
      if (!(supAmt > 0)) return toast("Enter a supply amount");
      st.sups.push({ t: m.ticker, a: supAsset, amt: supAmt }); save(); supAmt = 0; toast("Supplied " + supAsset);
    } else {
      const p = posOf(m); if (!p || !p.debtUsd) return toast("No debt in this vault");
      const a = p.asset === "WBTC" ? repayAmt * BTC : repayAmt; if (!(a > 0)) return toast("Enter a repay amount");
      p.debtUsd = Math.max(0, p.debtUsd - a); if (p.debtUsd < 0.01) p.debtUsd = 0;
      save(); repayAmt = 0; toast(p.debtUsd ? "Repaid" : "Debt repaid");
    }
    renderAll();
  };
}
const pa6 = p => p.asset === "WBTC" ? 6 : 2;
function side() {
  const m = cur, p = posOf(m);
  const c = mode === "borrow" || !p ? calc(m, collat, ltvP, asset) : posCalc(m);
  $("#h-tk").textContent = "$" + m.ticker;
  const hf = c.hf, h = health(hf);
  $("#h-hf").textContent = isFinite(hf) ? hf.toFixed(2) : "∞";
  $("#h-hf").style.color = h.cls ? "#F97316" : "#F4F5F7";
  $("#h-word").textContent = "Health factor · " + hfWord(hf).toLowerCase();
  leds($("#h-leds"), hf);
  $("#h-hf").style.color = hfColor(hf);
  $("#p-px").textContent = px(m.priceUsd); $("#p-sats").textContent = sats(m.priceNative);
  $("#p-liq").textContent = c.liqPx && (mode !== "borrow" || ltvP > 0) && (p || mode === "borrow") ? px(c.liqPx) : "—";
  $("#p-max").textContent = pct(m.ltv, 0) + " / " + pct(m.lt, 0);
  $("#p-apr").textContent = pct(rate(m.util));
  $("#p-util").textContent = pct(m.util, 0);
  $("#p-cap").textContent = usd(m.capUsd);
  curve(m);
  positions();
}
function curve(m) {
  const svg = $("#curve"); if (!svg) return;
  const W = 440, H = 190, L = 40, Rr = 12, T = 12, B = 30;
  const maxR = rate(1) * 1.08;
  const X = u => L + u * (W - L - Rr), Y = r => T + (1 - r / maxR) * (H - T - B);
  const FM = 'font-family="JetBrains Mono, monospace" font-size="10.5" fill="#5C6370"';
  let s = '<defs><linearGradient id="ca" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F97316" stop-opacity=".28"/><stop offset="1" stop-color="#F97316" stop-opacity="0"/></linearGradient></defs>';
  [0, 0.25, 0.5, 0.75, 1].forEach(u => { s += '<line x1="' + X(u) + '" y1="' + T + '" x2="' + X(u) + '" y2="' + (H - B) + '" stroke="rgba(255,255,255,.04)"/>'; s += '<text x="' + X(u) + '" y="' + (H - 10) + '" text-anchor="middle" ' + FM + '>' + (u * 100) + '%</text>'; });
  [0, 0.5, 1].forEach(f => { const r = maxR * f; s += '<line x1="' + L + '" y1="' + Y(r) + '" x2="' + (W - Rr) + '" y2="' + Y(r) + '" stroke="rgba(255,255,255,.05)"/>'; s += '<text x="' + (L - 8) + '" y="' + (Y(r) + 3.5) + '" text-anchor="end" ' + FM + '>' + Math.round(r * 100) + '%</text>'; });
  const pts = []; for (let i = 0; i <= 100; i++) { const u = i / 100; pts.push(X(u).toFixed(1) + " " + Y(rate(u)).toFixed(1)); }
  s += '<path d="M' + pts.join(" L") + ' L' + X(1) + ' ' + (H - B) + ' L' + X(0) + ' ' + (H - B) + ' Z" fill="url(#ca)"/>';
  s += '<path d="M' + pts.join(" L") + '" fill="none" stroke="#F97316" stroke-width="2" stroke-linejoin="round"/>';
  s += '<line x1="' + X(R.kink) + '" y1="' + T + '" x2="' + X(R.kink) + '" y2="' + (H - B) + '" stroke="rgba(255,255,255,.18)" stroke-dasharray="3 4"/>';
  s += '<text x="' + (X(R.kink) - 6) + '" y="' + (T + 12) + '" text-anchor="end" ' + FM + '>kink 80%</text>';
  const u = m.util; s += '<circle cx="' + X(u) + '" cy="' + Y(rate(u)) + '" r="9" fill="rgba(249,115,22,.18)"/><circle cx="' + X(u) + '" cy="' + Y(rate(u)) + '" r="4.5" fill="#F97316" stroke="#111317" stroke-width="2"/>';
  svg.innerHTML = s;
  $("#rc-s").textContent = "$" + m.ticker + " · " + pct(u, 0) + " util · " + pct(rate(u)) + " APR";
}
function positions() {
  const el = $("#pos"); if (!el) return;
  const ps = st.wallet ? st.pos.filter(p => p.coll > 0) : [], ss = st.wallet ? st.sups : [];
  $("#pos-count").textContent = st.wallet ? (ps.length + ss.length) + " open" : "";
  if (!ps.length && !ss.length) { el.innerHTML = '<div class="empty">' + (st.wallet ? "No open positions yet. Open a vault to borrow." : "Connect your wallet to view positions.") + '</div>'; return; }
  let h = '<table><thead><tr><th>Vault</th><th>Collateral</th><th>Debt</th><th>HF</th><th></th></tr></thead><tbody>';
  ps.forEach(p => { const c = posCalc(byT(p.t)); h += '<tr><td>$' + p.t + '</td><td>' + amtFmt(p.coll) + '</td><td>' + (p.debtUsd ? "$" + grp(p.debtUsd, 2) : "Repaid") + '</td><td>' + (isFinite(c.hf) ? c.hf.toFixed(2) : "∞") + '</td><td><button class="x" data-c="' + p.t + '">Close</button></td></tr>'; });
  ss.forEach((s, i) => { h += '<tr><td>$' + s.t + '</td><td>—</td><td>' + (s.a === "WBTC" ? s.amt + " WBTC" : "$" + grp(s.amt, 2)) + '</td><td>Supply</td><td><button class="x" data-s="' + i + '">Withdraw</button></td></tr>'; });
  el.innerHTML = h + "</tbody></table>";
  $$("#pos .x[data-c]").forEach(b => b.onclick = () => { st.pos = st.pos.filter(p => p.t !== b.dataset.c); save(); renderAll(); toast("Vault closed"); });
  $$("#pos .x[data-s]").forEach(b => b.onclick = () => { st.sups.splice(+b.dataset.s, 1); save(); renderAll(); toast("Withdrawn"); });
}

let renderAll = () => {};
let paneKey = null;
buildModal(); walletBtn();
if (PAGE === "home") home(); else appInit();
refresh(); setInterval(refresh, 60000);
})();
