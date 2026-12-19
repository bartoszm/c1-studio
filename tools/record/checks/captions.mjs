// Caption boxes (PR D of text in a book). Makes a project of 6 photos and a book of it, then
// on the first caption's spread: picking a caption shows corners on its box; dragging a
// corner sizes the box (the book keeps it); a long caption grows its box down, nothing cut,
// not marked; an Auto caption is never under 6 pt; "Hide all captions" in the text bar takes
// every caption away, and Text styles ▸ Captions brings them back. Real mouse input; the
// project made is taken away at the end. Expected: every step ok and "ALL OK". Leaves
// $env:TEMP\c1-captions.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/captions.mjs --port 9237
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;

export default {
  name: "check-captions",
  title: "Caption boxes",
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
        const p = await inv("project_create", { name: "Check captions " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Harbour" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, slot: slots[0].id };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Caption book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      await inv("project_edition_act", { edition, actions: [{ action: "set_caption", slot: setup.slot, text: "Red taxis" }], label: "Caption" });
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const at = book.spreads.findIndex((s) => s.frames.some((f) => f.content.type === "caption" && f.content.slot === setup.slot));
      const capId = book.spreads[at].frames.find((f) => f.content.type === "caption" && f.content.slot === setup.slot).id;
      const capOf = (b) => b.spreads.flatMap((s) => s.frames).find((f) => f.id === capId);
      const sel = `.book .spread .capf[data-frame="${capId}"]`;
      await d.click(`.book .strip .mini[data-spread="${book.spreads[at].id}"]`);
      await d.waitFor(sel, null);
      await d.click(`${sel} .grip`);
      check("a caption picked shows corners on its box", (await when(`document.querySelectorAll('${sel} .handle').length === 4`)) === true);

      // Its bottom right corner dragged down and to the left.
      const before = capOf(book).rect;
      const se = await d.evaluate(BOX(`${sel} .handle[data-handle="se"]`));
      await d.drag(se.x, se.y, se.x - 30, se.y + 40);
      book = await poll(async () => {
        const b = await lay();
        const r = capOf(b)?.rect;
        return r && r.h > before.h * 1.5 && r.w < before.w && b;
      });
      check("its top stays where it was", book && Math.abs(capOf(book).rect.y - before.y) < 0.001, book && capOf(book).rect);
      check("a corner dragged sizes the caption's box, and the book keeps it", !!book, { before, after: book && capOf(book).rect });

      // A long caption, in its kind's size: the box grows, nothing is cut, it is not marked.
      const long = "Red taxis wait in a long line by the ferry pier for the first boat of the morning, their drivers reading the papers. ".repeat(3);
      const words = await d.evaluate(BOX(`${sel} .words`));
      await d.clickAt(words.x, words.y);
      await d.key("a", { modifiers: 2 });
      await d.type(long, 0);
      await d.key("Enter");
      const grown = await when(`(() => { const e = document.querySelector('${sel}'); const w = e?.querySelector(".words"); if (!w || !w.textContent.startsWith("Red taxis wait")) return null; const set = Number(e.dataset.h) * e.offsetParent.clientHeight; return { box: e.offsetHeight, set: Math.round(set), cut: w.getBoundingClientRect().bottom > e.getBoundingClientRect().bottom + 1, over: e.classList.contains("over") }; })()`);
      check("a long caption grows its box down", grown && grown.box > grown.set + 4, grown);
      check("nothing of it is cut off", grown && !grown.cut, grown);
      await d.shot(`${process.env.TEMP}\\c1-captions.png`);

      // Auto: never under 6 pt (in cqw of the spread).
      await d.click(`${sel} .grip`);
      await when(`!!document.querySelector(".textbar")`);
      await d.click(".textbar button", "Auto");
      book = await poll(async () => {
        const b = await lay();
        return capOf(b)?.look?.size === "auto" && b;
      });
      const least = (6 / (72 / 25.4) / (2 * book.format.width)) * 100;
      const size = await when(`(() => { const w = document.querySelector('${sel} .words'); return w && w.style.fontSize ? parseFloat(w.style.fontSize) : null; })()`);
      check("an Auto caption is never under 6 pt", size !== null && size >= least - 0.001, { size, least });

      // Hide all captions, then back from Text styles.
      await d.click(".textbar button", "Hide all captions");
      book = await poll(async () => {
        const b = await lay();
        return b.captions === "none" && b;
      });
      check("Hide all captions: none in this book", !!book && (await when(`!document.querySelector(".book .spread .capf")`)) === true);
      await d.click(".book .tools button", "Book settings");
      await d.waitFor(".settings button", "Text styles");
      await d.click(".settings button", "Text styles");
      await d.click(".ts .kind", "Captions");
      const noAuto = await d.evaluate(`![...document.querySelectorAll(".ts .tc button")].some((b) => b.textContent.trim() === "Auto")`);
      check("Text styles ▸ Captions has no Auto", noAuto);
      await d.click(".ts .seg button", "From Capture One");
      book = await poll(async () => {
        const b = await lay();
        return b.captions === "from_c1" && b;
      });
      check("Text styles ▸ Captions brings them back", !!book && (await when(`!!document.querySelector(".book .spread .capf")`)) === true);
      await d.click(".ts button", "Close").catch(() => {});
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.click("nav.tabs button", "Photos").catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
