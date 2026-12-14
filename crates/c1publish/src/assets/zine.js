(() => {
  const body = document.body;
  const spreads = [...document.querySelectorAll(".sp")];
  const total = Number(body.dataset.pages);
  if (!total) return;
  const rtl = body.dataset.binding === "right";
  const narrow = matchMedia("(max-aspect-ratio: 1/1), (max-width: 640px)");
  const pagesOf = (sp) => [...sp.querySelectorAll(".pg[data-i]")].map((p) => Number(p.dataset.i));
  const spreadOf = new Map();
  spreads.forEach((sp, s) => pagesOf(sp).forEach((i) => spreadOf.set(i, s)));
  const count = document.getElementById("count");
  const prev = document.getElementById("prev");
  const next = document.getElementById("next");
  let cur = 0;

  const clamp = (i) => Math.max(0, Math.min(total - 1, i));
  const spreadNow = () => spreadOf.get(cur) ?? 0;

  function show() {
    const solo = narrow.matches;
    body.classList.toggle("solo", solo);
    spreads.forEach((sp, s) => sp.classList.toggle("on", s === spreadNow()));
    document.querySelectorAll(".pg.cur").forEach((p) => p.classList.remove("cur"));
    const page = document.querySelector(`.pg[data-i="${cur}"]`);
    if (solo && page) page.classList.add("cur");
    const shown = solo ? [cur] : pagesOf(spreads[spreadNow()]);
    const first = shown[0] + 1;
    const last = shown[shown.length - 1] + 1;
    count.textContent = `${first === last ? first : `${first}–${last}`} / ${total}`;
    const at = solo ? cur : spreadNow();
    prev.disabled = at === 0;
    next.disabled = at === (solo ? total - 1 : spreads.length - 1);
    history.replaceState(null, "", `#p=${cur + 1}`);
    const near = solo ? [cur - 1, cur + 1] : [spreadNow() - 1, spreadNow() + 1];
    for (const n of near) {
      const target = solo ? document.querySelector(`.pg[data-i="${n}"]`) : spreads[n];
      if (target) target.querySelectorAll("img").forEach((img) => (img.loading = "eager"));
    }
  }

  function step(d) {
    if (narrow.matches) {
      cur = clamp(cur + d);
    } else {
      const s = Math.max(0, Math.min(spreads.length - 1, spreadNow() + d));
      cur = pagesOf(spreads[s])[0] ?? cur;
    }
    show();
  }

  const forward = (d) => step(rtl ? -d : d);

  function fromHash() {
    const m = /#p=(\d+)/.exec(location.hash);
    cur = m ? clamp(Number(m[1]) - 1) : 0;
    show();
  }

  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "ArrowRight") forward(1);
    else if (e.key === "ArrowLeft") forward(-1);
    else if (e.key === "PageDown" || e.key === " ") step(1);
    else if (e.key === "PageUp") step(-1);
    else if (e.key === "Home") { cur = 0; show(); }
    else if (e.key === "End") { cur = total - 1; show(); }
    else return;
    e.preventDefault();
  });
  document.getElementById("stage").addEventListener("click", (e) => forward(e.clientX < innerWidth / 2 ? -1 : 1));
  prev.addEventListener("click", () => step(-1));
  next.addEventListener("click", () => step(1));
  let from = null;
  document.addEventListener("touchstart", (e) => { from = e.changedTouches[0]; }, { passive: true });
  document.addEventListener("touchend", (e) => {
    if (!from) return;
    const dx = e.changedTouches[0].clientX - from.clientX;
    const dy = e.changedTouches[0].clientY - from.clientY;
    from = null;
    if (Math.abs(dx) > 40 && Math.abs(dx) > 1.5 * Math.abs(dy)) forward(dx < 0 ? 1 : -1);
  }, { passive: true });
  addEventListener("hashchange", fromHash);
  narrow.addEventListener("change", show);
  fromHash();
})();
