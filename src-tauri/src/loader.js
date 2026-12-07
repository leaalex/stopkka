(function () {
  var id = "stopka-loader";
  if (!document.documentElement || document.getElementById(id) || location.protocol === "tauri:") return;

  var style = document.createElement("style");
  style.textContent =
    "#" + id + "{position:fixed;inset:0;z-index:2147483647;display:grid;place-items:center;background:#1c1c1e}" +
    "#" + id + " .mark{display:grid;grid-template-columns:42px 42px;gap:10px;width:94px}" +
    "#" + id + " i{display:block;height:36px;border-radius:8px;background:#6e6e73;animation:stopka-bright 1.2s ease-in-out infinite}" +
    "#" + id + " i:nth-child(2){animation-delay:.4s}" +
    "#" + id + " i:nth-child(3){grid-column:1 / -1;height:40px;animation-delay:.8s}" +
    "@keyframes stopka-bright{0%,70%,100%{background:#6e6e73}35%{background:#f5f5f7}}";
  document.documentElement.appendChild(style);

  var el = document.createElement("div");
  el.id = id;
  el.innerHTML = '<div class="mark"><i></i><i></i><i></i></div>';
  document.documentElement.appendChild(el);

  function hide() {
    var node = document.getElementById(id);
    if (node) node.remove();
    style.remove();
  }
  if (document.readyState === "complete") hide();
  else window.addEventListener("load", hide, { once: true });
})();
