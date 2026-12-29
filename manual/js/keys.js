// The keys a page names, as the system names them: each <kbd data-key="id"> gets the keys shortcuts.js has for it
// (core/score_core/src/shortcuts.rs's table, as the build wrote it, or as the editor wrote it when it opened the
// manual: its system, and the shortcut REAPER has for it). On macOS, Ctrl is Command and Alt is Option.
(function () {
  var given = window.RAVEL_KEYS || { keys: {} };
  var system = given.system ||
    (/mac/i.test((navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "") ? "macos" : "other");
  var mac = system === "macos";
  var MODS = { Ctrl: "\u2318", Alt: "\u2325", Shift: "\u21e7" };   // (Command, Option, Shift)
  var ORDER = ["Alt", "Shift", "Ctrl"];                             // (as macOS writes them: Option Shift Command)
  var NAMES = { Enter: "Return", Left: "\u2190", Right: "\u2192", Up: "\u2191", Down: "\u2193" };

  // one key and its modifiers, as the system names them: Ctrl+Shift+H, or on macOS ⇧⌘H (and the arrows as arrows)
  function one(k) {
    if (!mac) return k;
    var parts = k.split("+");
    var key = parts.pop();
    if (key === "") { key = "+"; parts.pop(); }                     // (the + key itself)
    parts.sort(function (a, b) { return ORDER.indexOf(a) - ORDER.indexOf(b); });
    return parts.map(function (m) { return MODS[m] || m + "+"; }).join("") + (NAMES[key] || key);
  }

  // each key in a <kbd> of its own, kept on one line, with a comma between two that do it
  function shown(el, keys) {
    var out = document.createElement("span");
    out.setAttribute("data-key", el.getAttribute("data-key"));
    keys.forEach(function (k, i) {
      if (i > 0) out.appendChild(document.createTextNode(", "));
      var kbd = document.createElement("kbd");
      kbd.style.whiteSpace = "nowrap";
      kbd.textContent = k;
      out.appendChild(kbd);
    });
    el.replaceWith(out);
  }

  document.querySelectorAll("kbd[data-key]").forEach(function (el) {
    var id = el.getAttribute("data-key");
    if (id === "toggle") {
      // (REAPER's, as it names it; the editor's file says when there's none)
      shown(el, [given.toggle || (given.system ? "None set" : "Set in REAPER")]);
      return;
    }
    var keys = given.keys[id];
    if (keys) shown(el, keys.split(", ").map(one));
  });
})();
