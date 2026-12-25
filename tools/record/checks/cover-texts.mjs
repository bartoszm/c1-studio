// The texts of a book's cover, moved and picked (#221). Makes a project of 6 photos and a zine
// with a cover of two texts: Tab picks them in turn, Esc gives a drag up, longer words widen
// their box, Put back and Delete right after an arrow, T and Enter, a bar too narrow for its
// buttons, the halves of one photo round the cover. Real mouse and key input; the project made
// is taken away at the end. Expected: every step ok and "ALL OK". Leaves
// $env:TEMP\c1-cover-narrow.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/cover-texts.mjs --port 9239
export default {
  name: "check-cover-texts",
  title: "The texts of a cover",
  async run(d) {
    await d.waitFor("nav.tabs button", "Photos", { timeout: 900000 });
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok: !!ok });
      console.log(JSON.stringify({ step, ok: !!ok, got: ok ? undefined : got }));
    };
    const inv = (cmd, args) => d.invoke(cmd, args);
    const poll = async (fn, timeout = 6000) => {
      const until = Date.now() + timeout;
      for (;;) {
        const v = await fn();
        if (v || Date.now() > until) return v;
        await d.sleep(60);
      }
    };
    const when = (expr) => poll(() => d.evaluate(expr));
    const ROOM = ["side-off", "project-pool-off", "project-strip-off"];
    const keptRoom = await d.evaluate(`JSON.stringify(${JSON.stringify(ROOM)}.map((k) => localStorage.getItem(k)))`);
    const keptSettings = await d.evaluate(`localStorage.getItem("settings")`);
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    let project = null;
    try {
      await d.evaluate(`(() => { const s = JSON.parse(localStorage.getItem("settings") ?? "{}"); delete s.newBook; localStorage.setItem("settings", JSON.stringify(s)); })(); ${JSON.stringify(ROOM)}.forEach((k) => localStorage.setItem(k, "1")); location.reload()`);
      await d.sleep(1500);
      await d.waitFor("nav.tabs button", "Photos", { timeout: 120000 });
      await d.settle();
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const p = await inv("project_create", { name: "Check cover texts " + new Date().toISOString().slice(0, 19) });
        const rows = (await inv("query", { filter: {}, options: { limit: 40, offset: 0 } })).rows;
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const { doc } = await inv("project_doc", { version: p.current });
        const keys = doc.pool.map((e) => e.photo.key);
        const slots = keys.slice(0, 6).map((k) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [k], chosen: k }, note: "" }));
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }] });
        localStorage.setItem("project", p.id);
        return { id: p.id, keys };
      })()`);
      project = setup.id;
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm .kinds button", "Zine");
      await d.type("Taxis", 10);
      await d.click(".confirm .kinds button", "Zine");
      await when(`document.querySelector('.confirm [aria-label="Cover"] .on')?.textContent === "On"`);
      await d.click(".confirm .buttons button", "Create");
      await when(`document.querySelectorAll(".book .strip .mini").length > 3`);
      const edition = (await inv("project_editions", { id: project }))[0].id;
      const cover = async () => (await inv("project_edition_layout", { edition })).view.doc.layout.cover ?? null;
      const until = (test) => poll(async () => { const c = await cover(); return test(c) && (c ?? true); });

      await d.click('.book .strip .mini[data-covers="Front cover"]');
      await when(`!!document.querySelector('.stage [data-cover="front"] .ph img')`);
      const boxOf = (n) => d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="front"] [data-text="${n}"] span').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
      const pageH = await d.evaluate(`document.querySelector('.stage [data-cover="front"]').getBoundingClientRect().height`);
      const c0 = await cover();
      await inv("project_edition_act", { edition, actions: [{ action: "set_cover", cover: { ...c0, front: { ...c0.front, text: "Hong Kong", more: [{ text: "No. 1", at: { x: 0.2, y: 0.8, w: 0.4, h: 0.04 }, style: {} }] } } }], label: "check" });
      await d.evaluate(`location.reload()`);
      await d.sleep(1500);
      await when(`!!document.querySelector('.book .strip .mini[data-covers="Front cover"]')`);
      await d.click('.book .strip .mini[data-covers="Front cover"]');
      await when(`!!document.querySelector('.stage [data-cover="front"] [data-text="0"]')`);

      // The words moved, and what comes right after; from the keyboard too.
      await d.evaluate(`document.querySelector(".stage .spread").focus()`);
      const pickedText = () => d.evaluate(`document.querySelector('.stage [data-cover="front"] .words.sel')?.dataset.text ?? null`);
      await d.key("Tab");
      const tab1 = await pickedText();
      await d.key("Tab");
      const tab2 = await pickedText();
      await d.key("Tab", { modifiers: 8 });
      check("Tab picks the cover's texts in turn, Shift+Tab goes back", tab1 === "-1" && tab2 === "0" && (await pickedText()) === "-1", [tab1, tab2, await pickedText()]);
      const main = await boxOf(-1);
      let moving = false;
      await Promise.all([d.drag(main.x, main.y, main.x, main.y + pageH * 0.4, { ms: 1500 }), poll(async () => (await boxOf(-1)).y > main.y + 20).then((on) => { moving = on; return d.key("Escape"); })]);
      await d.sleep(400);
      check("Esc gives a drag of the words up", moving && !(await cover()).front.at && Math.abs((await boxOf(-1)).y - main.y) < 1, (await cover()).front);
      await d.drag(main.x, main.y, main.x, main.y + pageH * 0.2, { ms: 300 });
      const slim = await until((c) => c.front.at);
      await d.sleep(600);
      await d.key("Enter");
      await when(`document.activeElement?.matches('.stage [data-cover="front"] [contenteditable]') ?? false`);
      await d.type("Hong Kong by taxi", 10);
      await d.key("Enter");
      const refit = await until((c) => c.front.text === "Hong Kong by taxi");
      const mid = (r) => r.x + r.w / 2;
      check("longer words widen a box that only held the old ones", refit?.front?.at.w > slim.front.at.w * 1.2 && (refit.front.at.x === slim.front.at.x || Math.abs(mid(refit.front.at) - mid(slim.front.at)) < 0.03), [slim?.front?.at, refit?.front?.at]);
      await d.sleep(300);
      await d.key("ArrowDown");
      await d.evaluate(`[...document.querySelectorAll(".book .ebar button")].find((b) => b.textContent.trim() === "Put back").click()`);
      await until((c) => !c.front.at);
      await d.sleep(900);
      check("Put back right after an arrow stays", !(await cover()).front.at, (await cover()).front);
      await d.evaluate(`document.querySelector(".stage .spread").focus()`);
      await d.key("t");
      await when(`!!document.querySelector(".stage .tool")`);
      await d.key("Enter");
      const typing = await when(`document.activeElement?.matches(".stage .tool [contenteditable]") ?? false`);
      await d.type("No. 2", 10);
      await d.key("Enter");
      check("T and Enter type a text with no mouse", typing && (await until((c) => c.front.more?.[1]?.text === "No. 2")), await cover());
      // The bar narrower than what it holds: its last buttons stay in sight, the wheel shows the rest.
      const bar = await d.evaluate(`(() => { const b = document.querySelector(".book .textbar"); b.style.maxWidth = "420px"; const [o, i] = [b.getBoundingClientRect(), b.querySelector(".end").getBoundingClientRect()]; return { over: b.scrollWidth > b.clientWidth, seen: i.right <= o.right + 1 && i.left >= o.left, x: o.left + 60, y: o.top + o.height / 2 }; })()`);
      await d.wheel(bar.x, bar.y, 300);
      check("a bar too narrow keeps its last buttons in sight and scrolls by the wheel", bar.over && bar.seen && (await when(`document.querySelector(".book .textbar").scrollLeft > 0`)), bar);
      await d.shot(process.env.TEMP + "\\c1-cover-narrow.png");
      await d.evaluate(`document.querySelector(".book .textbar").style.maxWidth = ""`);
      // The first text moved by an arrow and taken out at once: the other one stays where it is.
      const other = (await cover()).front.more[1].at;
      await d.evaluate(`document.querySelector(".stage .spread").focus()`);
      await d.key("Tab", { modifiers: 8 });
      const first0 = await pickedText();
      await d.key("ArrowDown");
      await d.key("Delete");
      await until((c) => c.front.more?.length === 1);
      await d.sleep(900);
      const left = (await cover()).front.more;
      check("a text moved and taken out at once leaves the other alone", first0 === "0" && left.length === 1 && left[0].text === "No. 2" && left[0].at.y === other.y, [first0, other, left]);

      // One photo round the cover: the half drawn beside the one shown is picked where it is.
      await d.click('.book .strip .mini[data-covers="Back cover"]');
      await d.click(".book .bar .tp", "Around the cover");
      await until((c) => c.front.layout === "around");
      await when(`document.querySelectorAll(".stage [data-cover]").length === 2`);
      const on = `document.querySelector(".book .strip .mini.on")?.dataset.covers`;
      const press = async (key) => { const p = await d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="${key}"]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height * 0.93]; })()`); await d.clickAt(...p); await when(`!!document.querySelector('.stage [data-cover="${key}"].sel')`); };
      const atBack = await d.evaluate(on);
      await press("front");
      check("the other half picked: the strip stays where it is", (await d.evaluate(on)) === atBack && (await d.evaluate(`!!document.querySelector('.stage [data-cover="front"].sel')`)), [atBack, await d.evaluate(on)]);
      await press("back");

      // A crop from the keyboard, started by its button: Enter keeps it and ends it.
      const zoom = async () => (await cover()).front.crop?.crop.zoom ?? null;
      const z0 = await zoom();
      await d.click(".book .bar button", "Crop");
      await when(`!!document.querySelector(".stage .photo.cropping")`);
      await d.key("+");
      await d.key("Enter");
      await d.sleep(600);
      check("Enter ends a crop started by its button, and keeps it", !(await d.evaluate(`!!document.querySelector(".stage .photo.cropping")`)) && (await zoom()) > (z0 ?? 1), [z0, await zoom(), await d.evaluate(`document.activeElement.outerHTML.slice(0, 120)`)]);
    } finally {
      await d.evaluate(keptSettings === null ? `localStorage.removeItem("settings")` : `localStorage.setItem("settings", ${JSON.stringify(keptSettings)})`).catch(() => {});
      if (project) await inv("project_delete", { id: project }).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
