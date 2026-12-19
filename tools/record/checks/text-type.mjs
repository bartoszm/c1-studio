// Typography (PR E of text in a book). Makes a project of 6 photos and a book of it, then:
// Text styles ▸ Captions: Bold and capitals set every caption bold and in capitals; letter
// spacing widens them; the font list is grouped (this book's, faces for books, then by
// kind), searched, and a font picked with Enter; the text bar's Italic slants one caption
// only. Real mouse and key input; the project made is taken away at the end. Expected:
// every step ok and "ALL OK". Leaves $env:TEMP\c1-text-type.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/text-type.mjs --port 9237
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;

export default {
  name: "check-text-type",
  title: "Typography",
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
        const p = await inv("project_create", { name: "Check type " + new Date().toISOString().slice(0, 19) });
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
      await d.type("Type book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      await inv("project_edition_act", { edition, actions: [{ action: "set_caption", slot: setup.slot, text: "Red taxis" }], label: "Caption" });
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const at = book.spreads.findIndex((s) => s.frames.some((f) => f.content.type === "caption" && f.content.slot === setup.slot));
      const capId = book.spreads[at].frames.find((f) => f.content.type === "caption" && f.content.slot === setup.slot).id;
      const sel = `.book .spread .capf[data-frame="${capId}"]`;
      await d.click(`.book .strip .mini[data-spread="${book.spreads[at].id}"]`);
      await d.waitFor(sel, null);
      const css = (q, prop) => d.evaluate(`(() => { const e = document.querySelector(${JSON.stringify(q)}); return e ? getComputedStyle(e)[${JSON.stringify(prop)}] : null; })()`);

      await d.click(".book .tools button", "Book settings");
      await d.waitFor(".settings button", "Text styles");
      await d.click(".settings button", "Text styles");
      await d.click(".ts .kind", "Captions");
      await d.click(".ts .face", "B");
      await d.click(".ts .face", "AA");
      book = await poll(async () => {
        const b = await lay();
        return b.looks.caption.weight === 700 && b.looks.caption.case === "upper" && b;
      });
      check("Bold and capitals set the captions' look", !!book, book?.styles.caption.style);
      check("the book window sets them bold", (await poll(async () => (await css(`${sel} .words`, "fontWeight")) === "700")) === true, await css(`${sel} .words`, "fontWeight"));
      check("and in capitals", (await css(`${sel} .words`, "textTransform")) === "uppercase");
      const spacing = await d.evaluate(BOX(".ts .controls input.num", 1));
      await d.clickAt(spacing.x, spacing.y);
      await d.key("a", { modifiers: 2 });
      await d.type("100", 30);
      await d.key("Tab");
      book = await poll(async () => {
        const b = await lay();
        return b.looks.caption.tracking === 100 && b;
      });
      check("letter spacing set", !!book, book?.looks.caption.tracking);
      check("the book window spaces them", parseFloat((await css(`${sel} .words`, "letterSpacing")) ?? "0") > 0, await css(`${sel} .words`, "letterSpacing"));

      await d.click(".ts .fp .current");
      await d.waitFor(".ts .fp .search", null);
      const titles = await d.evaluate(`[...document.querySelectorAll(".ts .fp .group")].map((g) => g.textContent.trim())`);
      check("the font list is grouped", titles.includes("Suggested for books") && titles.includes("Serif") && titles.includes("Sans serif"), titles);
      await d.type("georg", 30);
      const found = await d.evaluate(`[...document.querySelectorAll(".ts .fp .opt")].map((o) => o.textContent.trim())`);
      check("a search narrows it", found.length > 0 && found.every((n) => /georg/i.test(n)), found);
      await d.key("Enter");
      book = await poll(async () => {
        const b = await lay();
        return b.looks.caption.font && /georg/i.test(b.looks.caption.font) && b;
      });
      check("Enter picks the first found", !!book, book?.looks.caption.font);
      check("the list closes", await d.evaluate(`!document.querySelector(".ts .fp .pop")`));
      await d.click(".ts button", "Close");

      await d.click(`${sel} .grip`);
      await when(`!!document.querySelector(".textbar")`);
      await d.click(".textbar .face", "I");
      book = await poll(async () => {
        const b = await lay();
        return b.texts.some((t) => t.style.italic === true) && b;
      });
      check("the text bar's Italic gives one caption its own slant", !!book, book?.texts);
      check("the book window slants it", (await poll(async () => (await css(`${sel} .words`, "fontStyle")) === "italic")) === true);
      const other = book && book.spreads.flatMap((s) => s.frames).find((f) => f.content.type === "caption" && f.id !== capId);
      check("and no other caption", other && !other.look?.italic, other?.look);
      await d.shot(`${process.env.TEMP}\\c1-text-type.png`);
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.click("nav.tabs button", "Photos").catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
