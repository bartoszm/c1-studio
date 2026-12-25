// Text near the cut (PR F of text in a book). Makes a project of 6 photos and a book of it:
// no text of the book as laid out is near the cut; a text added and dragged to the page's
// outer edge is marked (orange) and the bar says why; Box in the text bar draws a box
// behind it. Real mouse input; the project made is taken away at the end. Expected: every
// step ok and "ALL OK". Leaves $env:TEMP\c1-text-safety.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/text-safety.mjs --port 9237

const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, top: r.top, w: r.width, h: r.height }; })()`;

export default {
  name: "check-text-safety",
  title: "Text near the cut",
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
        const p = await inv("project_create", { name: "Check safety " + new Date().toISOString().slice(0, 19) });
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
      await d.type("Safety book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const edged = [];
      for (const s of book.spreads) {
        await d.click(`.book .strip .mini[data-spread="${s.id}"]`);
        await d.sleep(250);
        const here = await d.evaluate(`[...document.querySelectorAll(".book .stage .spread .edge")].map((e) => ({ cls: e.className, why: e.title, style: e.getAttribute("style")?.slice(0, 80), words: e.textContent.trim().slice(0, 40) }))`);
        edged.push(...here);
      }
      check("no text of the book as laid out is near the cut", edged.length === 0, edged);

      const at = book.spreads.findIndex((s) => s.pages[0] != null && s.template[0] !== "spread" && s.frames.some((f) => f.key));
      await d.click(`.book .strip .mini[data-spread="${book.spreads[at].id}"]`);
      await d.sleep(300);
      await d.click(".book .templates button", "left");
      await d.click(".book .texttool");
      await d.waitFor(".book .stage .tool", null);
      await d.clickAt(...(await d.evaluate(`(() => { const r = document.querySelector(".book .stage .spread").getBoundingClientRect(); return [r.left + r.width * 0.06, r.top + r.height * 0.08]; })()`)));
      await when(`document.activeElement?.matches?.('.book .stage .tool [contenteditable]') ?? false`);
      await d.type("Star Ferry", 20);
      await d.key("Enter");
      const added = (b) => b.spreads[at].frames.find((f) => f.content.type === "text" && f.content.added);
      book = await poll(async () => {
        const b = await lay();
        return added(b)?.content.text === "Star Ferry" && b;
      });
      const id = added(book).id;
      const sel = `.book .spread [data-frame="${id}"]`;
      check("the text added is safe where it lands", !(await d.evaluate(`document.querySelector(${JSON.stringify(sel)}).classList.contains("edge")`)));

      // Dragged left until its left edge is 2 mm from the page's outer edge.
      const r0 = added(book).rect;
      const box = await d.evaluate(BOX(sel));
      const spreadBox = await d.evaluate(BOX(".book .stage .spread"));
      const dx = ((2 / book.format.width - r0.x) * spreadBox.w) / 2;
      await d.click(sel);
      await d.drag(box.x, box.y, box.x + dx, box.y, { ms: 600 });
      book = await poll(async () => {
        const b = await lay();
        return added(b) && added(b).rect.x < r0.x - 0.01 && b;
      });
      check("dragged near the edge", !!book, book && added(book).rect);
      const marked = await poll(async () => d.evaluate(`document.querySelector(${JSON.stringify(sel)})?.classList.contains("edge") ?? false`));
      check("it is marked", marked === true);
      await d.click(sel);
      const why = await poll(async () => d.evaluate(`document.querySelector(".book .cut")?.textContent ?? ""`));
      check("the bar says why", /page's edge/.test(why || ""), why);

      await when(`!!document.querySelector(".textbar")`);
      await d.click(".textbar button", "Off");
      book = await poll(async () => {
        const b = await lay();
        return b.texts.some((t) => ["#ffffffcc", "#000000b3"].includes(t.style.back)) && b;
      });
      check("Box in the text bar sets a box behind it", !!book, book?.texts);
      const bg = await poll(async () => {
        const c = await d.evaluate(`getComputedStyle(document.querySelector(${JSON.stringify(sel)})).backgroundColor`);
        return c && c !== "rgba(0, 0, 0, 0)" && c;
      });
      check("the book window draws it", !!bg, bg);
      await d.shot(`${process.env.TEMP}\\c1-text-safety.png`);
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.click("nav.tabs button", "Photos").catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
