(() => {
  const body = document.body;
  const spreads = [...document.querySelectorAll(".sp")];
  const total = Number(body.dataset.pages);
  if (!total || !spreads.length) return;
  const rtl = body.dataset.binding === "right";
  // A page at a time where two would be too small: a phone, or a tall window.
  const narrow = matchMedia("(max-aspect-ratio: 1/1), (max-width: 640px)");
  const pagesOf = (sp) => [...sp.querySelectorAll(".pg[data-i]")].map((p) => Number(p.dataset.i));
  const spreadOf = new Map();
  spreads.forEach((sp, s) => pagesOf(sp).forEach((i) => spreadOf.set(i, s)));
  const all = [...spreadOf.keys()].sort((a, b) => a - b);
  const count = document.getElementById("count");
  const prev = document.getElementById("prev");
  const next = document.getElementById("next");
  const below = document.getElementById("below");
  let cur = all[0];

  const spreadNow = () => spreadOf.get(cur) ?? 0;
  const eager = (el) => el && el.querySelectorAll("img").forEach((img) => (img.loading = "eager"));

  function show() {
    const solo = narrow.matches;
    body.classList.toggle("solo", solo);
    spreads.forEach((sp, s) => sp.classList.toggle("on", s === spreadNow()));
    document.querySelectorAll(".pg.cur").forEach((p) => p.classList.remove("cur"));
    const page = document.querySelector(`.pg[data-i="${cur}"]`);
    if (page) page.classList.add("cur");
    document.querySelectorAll(".caps").forEach((c) => c.classList.toggle("on", solo && Number(c.dataset.i) === cur));
    body.style.setProperty("--below", solo ? `${below.offsetHeight}px` : "0px");
    const shown = solo ? [cur] : pagesOf(spreads[spreadNow()]);
    const first = Math.min(...shown) + 1;
    const last = Math.max(...shown) + 1;
    count.textContent = `${first === last ? first : `${first}–${last}`} / ${total}`;
    const at = solo ? all.indexOf(cur) : spreadNow();
    const end = solo ? all.length - 1 : spreads.length - 1;
    // The buttons go as the arrow keys do: left is back, unless the book reads leftwards.
    prev.disabled = rtl ? at >= end : at <= 0;
    next.disabled = rtl ? at <= 0 : at >= end;
    history.replaceState(null, "", `#p=${cur + 1}`);
    if (solo) {
      eager(document.querySelector(`.pg[data-i="${all[at - 1]}"]`));
      eager(document.querySelector(`.pg[data-i="${all[at + 1]}"]`));
    } else {
      eager(spreads[at - 1]);
      eager(spreads[at + 1]);
    }
  }

  function step(d) {
    if (narrow.matches) {
      const at = Math.max(0, Math.min(all.length - 1, all.indexOf(cur) + d));
      cur = all[at];
    } else {
      const s = Math.max(0, Math.min(spreads.length - 1, spreadNow() + d));
      // At either end it stays, on the page it was at.
      if (s !== spreadNow()) cur = Math.min(...pagesOf(spreads[s]));
    }
    show();
  }
  // Left and right as the reader sees them: a book bound at the right reads leftwards.
  const toward = (d) => step(rtl ? -d : d);

  function fromHash() {
    const m = /#p=(\d+)/.exec(location.hash);
    const want = m ? Number(m[1]) - 1 : all[0];
    cur = all.includes(want) ? want : all[0];
    show();
  }

  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "ArrowRight") toward(1);
    else if (e.key === "ArrowLeft") toward(-1);
    else if (e.key === "PageDown" || e.key === " ") step(1);
    else if (e.key === "PageUp") step(-1);
    else if (e.key === "Home") { cur = all[0]; show(); }
    else if (e.key === "End") { cur = all[all.length - 1]; show(); }
    else return;
    e.preventDefault();
  });
  document.getElementById("stage").addEventListener("click", (e) => {
    if (getSelection()?.toString()) return;
    toward(e.clientX < innerWidth / 2 ? -1 : 1);
  });
  prev.addEventListener("click", () => toward(-1));
  next.addEventListener("click", () => toward(1));
  let from = null;
  document.addEventListener("touchstart", (e) => { from = e.touches.length === 1 ? e.changedTouches[0] : null; }, { passive: true });
  document.addEventListener("touchend", (e) => {
    if (!from) return;
    const dx = e.changedTouches[0].clientX - from.clientX;
    const dy = e.changedTouches[0].clientY - from.clientY;
    from = null;
    if (Math.abs(dx) > 40 && Math.abs(dx) > 1.5 * Math.abs(dy)) toward(dx < 0 ? 1 : -1);
  }, { passive: true });
  addEventListener("hashchange", fromHash);
  addEventListener("resize", show);
  narrow.addEventListener("change", show);
  fromHash();
})();
