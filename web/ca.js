/* $LETCHY CA copy-to-clipboard */
(function () {
  "use strict";
  var CA = "71JSUUrr2MinrCmh9qdMSP5HH2BAL42U1t7kLTWvETCH";
  function fallback(t) {
    var a = document.createElement("textarea"); a.value = t; a.setAttribute("readonly", "");
    a.style.cssText = "position:fixed;top:0;left:0;opacity:0"; document.body.appendChild(a); a.select();
    var ok = false; try { ok = document.execCommand("copy"); } catch (e) {}
    document.body.removeChild(a); return ok;
  }
  function copy(t) {
    if (navigator.clipboard && window.isSecureContext) return navigator.clipboard.writeText(t).catch(function () { fallback(t); });
    fallback(t); return Promise.resolve();
  }
  document.addEventListener("DOMContentLoaded", function () {
    document.querySelectorAll(".cabar").forEach(function (b) {
      var timer = null;
      b.addEventListener("click", function () {
        copy(CA).then(function () {
          if (window.SFX && SFX.snap) SFX.snap();
          b.classList.add("ok"); b.setAttribute("aria-label", "Copied $LETCHY contract address");
          clearTimeout(timer);
          timer = setTimeout(function () { b.classList.remove("ok"); b.setAttribute("aria-label", "Copy $LETCHY contract address"); }, 1500);
        });
      });
    });
  });
})();
