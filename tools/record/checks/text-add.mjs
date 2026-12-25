// Add text, the note on a missing photo and a text page typed at once (PR C2 of text in a
// book). Makes a project of 6 photos and a missing photo and a book of it, then: + Text
// adds a text on the page shown, typed in at once, in the Added texts look; dragged with
// its centre 1 mm off the page's centre, it lands on it; Delete takes it away; the missing
// photo's note is typed on its frame (the story's slot has it); Insert text page starts
// typing in the new page. Real mouse and key input; the project made is taken away at the
// end. Expected: every step ok and "ALL OK". Leaves $env:TEMP\c1-text-add.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/text-add.mjs --port 9237
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, top: r.top, w: r.width, h: r.height }; })()`;

export default {
  name: "check-text-add",
  title: "Add text",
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
        const p = await inv("project_create", { name: "Check add text " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        const missing = { id: crypto.randomUUID(), kind: { type: "placeholder", kind: "wanted", label: "" }, note: "" };
        slots.splice(2, 0, missing);
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Harbour" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, version: p.current, missing: missing.id };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Add book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const at = book.spreads.findIndex((s) => s.pages[0] != null && s.template[0] !== "spread" && s.frames.some((f) => f.key));
      await d.click(`.book .strip .mini[data-spread="${book.spreads[at].id}"]`);
      await d.sleep(300);
      await d.click(".book .templates button", "left");

      // The text tool: a click on the left page starts typing there; nothing typed, nothing made.
      await d.click(".book .texttool");
      await d.waitFor(".book .stage .tool", null);
      await d.clickAt(...(await d.evaluate(`(() => { const r = document.querySelector(".book .stage .spread").getBoundingClientRect(); return [r.left + r.width * 0.06, r.top + r.height * 0.08]; })()`)));
      await when(`document.activeElement?.matches?.('.book .stage .tool [contenteditable]') ?? false`);
      await d.key("Escape");
      check("Esc with no words makes no text", (await when(`!document.querySelector(".book .stage .tool")`)) && !(await lay()).spreads[at].frames.some((f) => f.content.added));
      await d.click(".book .texttool");
      await d.waitFor(".book .stage .tool", null);
      const sp = await d.evaluate(BOX(".book .stage .spread"));
      const [px, py] = [sp.x - sp.w / 2, sp.y - sp.h / 2];
      await d.drag(px + sp.w * 0.08, py + sp.h * 0.08, px + sp.w * 0.23, py + sp.h * 0.16, { ms: 300 });
      const typing = await when(`document.activeElement?.matches?.('.book .stage .tool [contenteditable]') ?? false`);
      check("a drag of the text tool draws the box typed in", typing);
      await d.type("Ferry at dusk", 20);
      await d.key("Enter");
      const added = (b) => b.spreads[at].frames.find((f) => f.content.type === "text" && f.content.added);
      book = await poll(async () => {
        const b = await lay();
        return added(b)?.content.text === "Ferry at dusk" && b;
      });
      check("its words are kept, as an added text", !!book, book && added(book));
      const overPhoto = (b) => { const r = added(b).rect; return b.spreads[at].frames.some((f) => f.key && f.rect.x < r.x + 0.1 && r.x + 0.1 < f.rect.x + f.rect.w && f.rect.y < r.y + r.h / 2 && r.y + r.h / 2 < f.rect.y + f.rect.h); };
      check("as large as it was drawn", book && Math.abs(added(book).rect.x - 0.16) < 0.01 && Math.abs(added(book).rect.w - 0.3) < 0.02 && added(book).rect.h > 0.07, book && added(book).rect);
      check("in the Added texts look, white over a photo", book && JSON.stringify(added(book).look) === JSON.stringify({ ...book.looks.added, ...(overPhoto(book) ? { colour: "#ffffff" } : {}) }));
      const id = added(book).id;

      // Dragged with its centre 1 mm left of the left page's centre: onto it, or
      // onto the photo's own centre, beside it.
      const r0 = added(book).rect;
      const box = await d.evaluate(BOX(`.book .spread [data-frame="${id}"]`));
      const spreadBox = await d.evaluate(BOX(".book .stage .spread"));
      const want = 0.5 - 1 / book.format.width - (r0.x + r0.w / 2); // in fractions of a page
      const dx = (want * spreadBox.w) / 2;
      await d.click(`.book .spread [data-frame="${id}"]`);
      await d.drag(box.x, box.y, box.x + dx, box.y + 6, { ms: 600 });
      book = await poll(async () => {
        const b = await lay();
        const r = added(b)?.rect;
        return r && Math.abs(r.x + r.w / 2 - r0.x - r0.w / 2) > 1e-4 && b;
      });
      const r1 = book && added(book).rect;
      check("dragged near the page's centre, it lands on it", r1 && [0.5, ...book.spreads[at].frames.filter((f) => f.key).map((f) => f.rect.x + f.rect.w / 2)].some((c) => Math.abs(r1.x + r1.w / 2 - c) < 1e-6), r1);
      await d.shot(`${process.env.TEMP}\\c1-text-add.png`);

      // Delete takes it away.
      await d.click(`.book .spread [data-frame="${id}"]`);
      await d.key("Delete");
      book = await poll(async () => {
        const b = await lay();
        return !added(b) && b;
      });
      check("Delete takes the added text away", !!book);

      // The note on the missing photo, typed on its frame.
      const ms = book.spreads.findIndex((s) => s.frames.some((f) => f.content.type === "slot" && f.content.slot === setup.missing));
      const mf = book.spreads[ms].frames.find((f) => f.content.type === "slot" && f.content.slot === setup.missing);
      await d.click(`.book .strip .mini[data-spread="${book.spreads[ms].id}"]`);
      await d.waitFor(`.book .spread [data-frame="${mf.id}"]`, null);
      await d.click(`.book .spread [data-frame="${mf.id}"]`);
      await d.key("Enter");
      check("Enter on a missing photo types its note", await when(`document.activeElement?.getAttribute?.("aria-label") === "Note on the missing photo"`));
      await d.type("Taxi rank at night", 20);
      await d.key("Enter");
      const label = await poll(async () => {
        const doc = (await inv("project_doc", { version: setup.version })).doc;
        const s = doc.sequence.sections.flatMap((x) => x.slots).find((x) => x.id === setup.missing);
        return s?.kind.label === "Taxi rank at night" && s.kind.label;
      });
      check("the story's missing photo has the note", !!label, label);
      check("and its frame shows it", await when(`document.querySelector('.book .spread [data-frame="${mf.id}"]')?.innerText.includes("Taxi rank at night") ?? false`));

      // Insert text page: typed in at once.
      await d.evaluate(`(() => { const s = document.querySelector(".book .stage .spread"); const r = s.getBoundingClientRect(); s.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + r.width * 0.25, clientY: r.top + 8 })); })()`);
      await d.waitFor("[role=menuitem]", "Insert text page after");
      await d.click("[role=menuitem]", "Insert text page after");
      check("Insert text page starts typing in it", await when(`document.activeElement?.getAttribute?.("aria-label") === "Text page"`, 8000));
      await d.type("Night shift", 20);
      await d.key("Enter");
      book = await poll(async () => {
        const v = await inv("project_edition_layout", { edition });
        return (v.view.doc.layout.inserts ?? []).some((i) => i.text === "Night shift") && v;
      });
      check("and keeps its words", !!book);
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.click("nav.tabs button", "Photos").catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
