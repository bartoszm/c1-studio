// The text bar of one text (PR C of text in a book). Makes a project of 6 photos and a book
// of it with a caption typed, then on the caption's spread: picking the caption shows the
// text bar; a size typed there sets that caption's size only (the bar's field is the same
// element all along); Auto sets it as large as fits its frame (measured in the window, it
// fits); Hide hides it (gone from the spread, back faintly with Hidden texts); a page
// number hidden by hand from its foot. Real mouse and key input; the project made is taken
// away at the end. Expected: every step ok and "ALL OK". Leaves $env:TEMP\c1-text-bar.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/text-bar.mjs --port 9237
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;

export default {
  name: "check-text-bar",
  title: "The text bar",
  async run(d) {
    await d.waitFor("nav.tabs button", "Photos", { timeout: 900000 });
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok: !!ok });
      console.log(JSON.stringify({ step, ok: !!ok, got }));
    };
    const inv = (cmd, args) => d.invoke(cmd, args);
    const poll = async (fn, timeout = 6000) => {
      const until = Date.now() + timeout;
      let v;
      for (;;) {
        v = await fn();
        if (v || Date.now() > until) return v;
        await d.sleep(60);
      }
    };
    const when = (expr, timeout) => poll(() => d.evaluate(expr), timeout);
    // Room for the spread: no sidebar, pool or story strip (put back at the end).
    const ROOM = ["side-off", "project-pool-off", "project-strip-off"];
    const keptRoom = await d.evaluate(`JSON.stringify(${JSON.stringify(ROOM)}.map((k) => localStorage.getItem(k)))`);
    const made = [];
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    try {
      await d.evaluate(`${JSON.stringify(ROOM)}.forEach((k) => localStorage.setItem(k, "1")); location.reload()`);
      await d.sleep(1500);
      await d.waitFor("nav.tabs button", "Photos", { timeout: 120000 });
      await d.settle();
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 6 } })).rows;
        const p = await inv("project_create", { name: "Check text bar " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Harbour" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, version: p.current, slot: slots[0].id };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Bar book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      await inv("project_edition_act", { edition, actions: [{ action: "set_caption", slot: setup.slot, text: "Red taxis by the ferry pier" }], label: "Caption" });
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const at = book.spreads.findIndex((s) => s.frames.some((f) => f.content.type === "caption" && f.content.slot === setup.slot));
      const capId = book.spreads[at].frames.find((f) => f.content.type === "caption" && f.content.slot === setup.slot).id;
      await d.click(`.book .strip .mini[data-spread="${book.spreads[at].id}"]`);
      await d.waitFor(`.book .spread .capf[data-frame="${capId}"]`, null);
      await d.click(`.book .spread .capf[data-frame="${capId}"] .grip`);
      const bar = await when(`!!document.querySelector(".textbar")`);
      check("picking a caption shows the text bar", bar, await d.evaluate(`document.querySelector(".textbar")?.getAttribute("aria-label")`));

      const capOf = (b) => b.spreads.flatMap((s) => s.frames).find((f) => f.id === capId);
      await d.evaluate(`document.querySelector(".textbar input.num").__mark = 1`);
      const size = await d.evaluate(BOX(".textbar input.num"));
      await d.clickAt(size.x, size.y);
      await d.key("a", { modifiers: 2 });
      await d.type("14", 30);
      await d.key("Enter");
      book = await poll(async () => {
        const b = await lay();
        return capOf(b)?.look?.pt === 14 && b;
      });
      check("a size typed sets that caption's size", !!book, capOf(book || (await lay()))?.look);
      const others = book ? book.spreads.flatMap((s) => s.frames).filter((f) => f.content.type === "caption" && f.id !== capId) : [];
      check("and no other caption's", others.every((f) => f.look?.pt === book.looks.caption.pt), others.map((f) => f.look?.pt));
      check("the bar's size field was never drawn again", await d.evaluate(`document.querySelector(".textbar input.num")?.__mark === 1`));
      check("the book keeps one text of its own look", book?.texts.length === 1, book?.texts);

      await d.click(".textbar button", "Auto");
      book = await poll(async () => {
        const b = await lay();
        return capOf(b)?.look?.size === "auto" && b;
      });
      check("Auto sets it to fit its frame", !!book);
      const fitted = await when(`(() => { const e = document.querySelector('.book .spread .capf[data-frame="${capId}"]'); const w = e?.querySelector(".words"); if (!w || !w.style.fontSize) return null; return { size: w.style.fontSize, fits: w.scrollHeight <= e.clientHeight + 1 }; })()`);
      check("the window measures it so it fits", fitted && fitted.fits, fitted);
      const unmarked = (await when(`!document.querySelector('.book .spread .capf.over[data-frame="${capId}"]')`)) === true;
      check("and does not mark it as running over", unmarked, (await d.evaluate(`(() => { const e = document.querySelector('.book .spread .capf[data-frame="${capId}"]'); return { why: e?.title, h: e?.offsetHeight, page: e?.offsetParent?.clientHeight, dataH: e?.dataset.h, style: e?.getAttribute("style"), words: e?.querySelector(".words")?.offsetHeight, text: e?.querySelector(".words")?.textContent }; })()`)));
      // The frame's style rewritten (a new colour): the fitted size stays.
      await d.evaluate(`(() => { const c = document.querySelector('.textbar input[type=color]'); c.value = "#aa2200"; c.dispatchEvent(new Event("input", { bubbles: true })); })()`);
      const kept = await poll(async () => (await lay()).texts[0]?.style.colour === "#aa2200" && (await d.evaluate(`document.querySelector('.book .spread .capf[data-frame="${capId}"] .words')?.style.fontSize`)), 4000);
      check("a new colour keeps the size it fits at", kept === fitted?.size, { kept, fitted: fitted?.size });
      await d.shot(`${process.env.TEMP}\\c1-text-bar.png`);

      await d.click(".textbar button", "Hide");
      book = await poll(async () => {
        const b = await lay();
        return capOf(b)?.hidden && b;
      });
      check("Hide hides the caption in the book", !!book);
      check("it is gone from the spread", (await when(`!document.querySelector('.book .spread .capf[data-frame="${capId}"]')`)) === true);
      await d.click(".book .tools button", "Hidden texts");
      check("Hidden texts shows it faintly", (await when(`!!document.querySelector('.book .spread .capf.hidden[data-frame="${capId}"]')`)) === true);

      const shownBefore = book.spreads[at].folios.filter(Boolean).length;
      const foot = await d.evaluate(BOX(`.book .spread .foot[aria-label^="Hide"]`));
      if (foot) {
                await d.clickAt(foot.x, foot.y);
        book = await poll(async () => {
          const b = await lay();
          return Object.keys(b.folio_pages).length === 1 && b;
        });
        check("a page number hidden by hand from its foot", book && book.spreads[at].folios.filter(Boolean).length === shownBefore - 1, book?.folio_pages);
      } else {
        check("a page number's foot is there", false);
      }
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.click("nav.tabs button", "Photos").catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
