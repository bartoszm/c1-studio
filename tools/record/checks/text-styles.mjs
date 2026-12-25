// A book's Text styles (Book settings ▸ Text styles…). Makes a project of 8 photos in one
// chapter and a book of it, then: a new book shows no number on its chapter's title page;
// the window opens from Book settings; a caption size typed in sets the captions' size in
// the book (the window's field is the same element all along: nothing in it is drawn
// again), a font picked sets their font, the chapter title's default box dragged to the
// top moves the title there, Page numbers ▸ Show off takes every number away (Head and First
// page 11 then put them at the head, counted from 11); Ctrl+Z takes
// the last change back. Real mouse and key input; the project made is taken away at the end.
// Expected: every step ok and "ALL OK" at the end. Leaves a picture of the window in
// $env:TEMP\c1-text-styles.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/text-styles.mjs --port 9237
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;

export default {
  name: "check-text-styles",
  title: "A book's text styles",
  async run(d) {
    await d.click("nav.tabs button", "Photos");
    await d.waitFor(".cell img", null, { timeout: 60000 });
    await d.reset();
    await d.settle();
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
    const made = [];
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    try {
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 8 } })).rows;
        const p = await inv("project_create", { name: "Check text styles " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Harbour" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, version: p.current };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Text book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const titled = book.spreads.flatMap((s) => [0, 1].filter((i) => s.sides[i].chapter && s.pages[i] != null).map((i) => s.folios[i]));
      check("a new book numbers no chapter title page", titled.length > 0 && titled.every((f) => !f), titled);
      check("its other pages are numbered", book.spreads.some((s) => s.folios.some(Boolean)));

      await d.click(".book .tools button", "Book setup");
      await d.waitFor(".settings button", "Text styles");
      await d.click(".settings button", "Text styles");
      await d.waitFor('[role="dialog"][aria-label="Text styles"]', null);
      check("Text styles… in Book settings opens the window", true);

      await d.click(".ts .kind", "Captions");
      await d.waitFor(".ts .controls", null);
      await d.evaluate(`document.querySelectorAll(".ts .controls input.num")[0].__mark = 1`);
      const size = await d.evaluate(BOX(".ts .controls input.num", 0));
      await d.clickAt(size.x, size.y);
      await d.key("a", { modifiers: 2 });
      await d.type("9", 30);
      await d.key("Enter");
      book = await poll(async () => {
        const b = await lay();
        return b.looks.caption.pt === 9 && b;
      });
      check("a size typed sets the captions' size", book && book.styles.caption.style.size === 9, book?.looks.caption);
      const want = (9 / (72 / 25.4) / (2 * book.format.width)) * 100;
      const SIZE = `getComputedStyle(document.querySelector(".book .spread")).getPropertyValue("--caption-size").trim()`;
      await when(`Math.abs(parseFloat(${SIZE}) - ${want}) < 0.001`);
      const css = await d.evaluate(SIZE);
      check("the book window draws them that size", Math.abs(parseFloat(css) - want) < 0.001, { css, want });
      check("the size field was never drawn again", await d.evaluate(`document.querySelectorAll(".ts .controls input.num")[0].__mark === 1`));

      // Ctrl+Z with the window open: the window shows the size before.
      await d.clickAt(size.x, size.y);
      await d.key("a", { modifiers: 2 });
      await d.type("11", 30);
      await d.key("Enter");
      await poll(async () => (await lay()).looks.caption.pt === 11);
      await d.click(".ts > b", "Text styles");
      await d.key("z", { modifiers: 2 });
      // (a run of style changes is one step: it may go back past 9 too)
      const undone = await poll(async () => {
        const b = await lay();
        return b.looks.caption.pt !== 11 && b;
      });
      const before = undone ? String(undone.styles.caption.style.size ?? "") : "?";
      const back = await when(`document.querySelectorAll(".ts .controls input.num")[0].value === ${JSON.stringify(before)}`);
      check("Ctrl+Z while the window is open shows the size before in it", back === true, { before, field: await d.evaluate(`document.querySelectorAll(".ts .controls input.num")[0].value`) });
      // Typed again for the steps below.
      await d.clickAt(size.x, size.y);
      await d.key("a", { modifiers: 2 });
      await d.type("9", 30);
      await d.key("Enter");
      await poll(async () => (await lay()).looks.caption.pt === 9);

      // The font list: searched, the first found picked with Enter.
      await d.click(".ts .fp .current");
      await d.waitFor(".ts .fp .find", null);
      const font = await (async () => {
        for (const name of ["Segoe UI", "Arial", "Verdana", "Calibri"]) {
          await d.evaluate(`(() => { const s = document.querySelector(".ts .fp .find"); s.value = ${JSON.stringify(name)}; s.dispatchEvent(new Event("input", { bubbles: true })); })()`);
          await d.sleep(100);
          if (await d.evaluate(`[...document.querySelectorAll(".ts .fp .opt")].some((o) => o.textContent.trim() === ${JSON.stringify(name)})`)) return name;
        }
        return null;
      })();
      if (font) {
        await d.evaluate(`(() => { const s = document.querySelector(".ts .fp .find"); s.value = ${JSON.stringify(font)}; s.dispatchEvent(new Event("input", { bubbles: true })); })()`);
        await d.sleep(100);
        // The family named exactly as typed comes first among those found.
        const first = await d.evaluate(`document.querySelector(".ts .fp .opt.on")?.textContent.trim()`);
        if (first !== font) await d.click(".ts .fp .opt", font);
        else await d.key("Enter");
        book = await poll(async () => {
          const b = await lay();
          return b.looks.caption.font === font && b;
        });
        check("a font picked sets the captions' font", !!book, font);
        const fam = await d.evaluate(`getComputedStyle(document.querySelector(".book .spread")).getPropertyValue("--caption-font")`);
        check("the book window sets them in it", fam.includes(font), fam);
      } else {
        check("the machine's fonts are listed", false, "none of Arial, Segoe UI, Verdana, Calibri");
      }

      await d.click(".ts .kind", "Chapter titles");
      await d.waitFor(".ts .box", null);
      const bx = await d.evaluate(BOX(".ts .box"));
      const mb = await d.evaluate(BOX(".ts .mbox"));
      await d.drag(bx.x, bx.y, bx.x, bx.y - (bx.top - mb.top) - 2, { ms: 500 });
      book = await poll(async () => {
        const b = await lay();
        return b.styles.title.frame && b;
      });
      check("the title's box dragged to the top is kept, snapped to the margin", book && Math.abs(book.styles.title.frame.y) < 1e-6, book?.styles.title.frame);
      const titleFrame = book?.spreads.flatMap((s) => s.frames).find((f) => f.content.type === "section");
      const m = book.format.margins.top / book.format.height;
      check("the chapter's title goes there", titleFrame && Math.abs(titleFrame.rect.y - m) < 1e-6, titleFrame?.rect);

      await d.shot(`${process.env.TEMP}\\c1-text-styles.png`);

      await d.click(".ts .kind", "Page numbers");
      await d.waitFor(".ts label.check", "Show page numbers");
      await d.click(".ts label.check", "Show page numbers");
      book = await poll(async () => {
        const b = await lay();
        return !b.folios.show && b;
      });
      check("Show page numbers off takes every number away", book && book.spreads.every((s) => s.folios.every((f) => !f)));
      check("the book window shows none", (await when(`document.querySelectorAll(".book .spread .folio").length === 0`)) === true);

      await d.click(".ts .buttons button", "Close");
      await d.key("z", { modifiers: 2 });
      book = await poll(async () => {
        const b = await lay();
        return b.folios.show && b;
      });
      check("Ctrl+Z gives the page numbers back", !!book);
      check("and keeps the text styles", book && book.looks.caption.pt === 9);

      // Page numbers at the head, counted from 11.
      const numbered = book && book.spreads.find((s) => s.folios.some(Boolean));
      if (numbered) await d.click(`.book .strip .mini[data-spread="${numbered.id}"]`);
      await d.sleep(300);
      if (!(await d.evaluate(`!!document.querySelector(".ts .kind")`))) {
        if (!(await d.evaluate(`!!document.querySelector(".settings button")`))) await d.click(".book .tools button", "Book setup");
        await d.waitFor(".settings button", "Text styles");
        await d.click(".settings button", "Text styles");
      }
      await d.click(".ts .kind", "Page numbers");
      await d.click(".ts .seg button", "Head");
      book = await poll(async () => {
        const b = await lay();
        return b.folios.at === "top" && b;
      });
      check("Head puts page numbers at the head of the page", !!book, book?.folios);
      const drawn = (await when(`!!document.querySelector(".book .spread .folio.top")`)) === true;
      check("the book window draws them there", drawn, drawn || (await d.evaluate(`({ folios: document.querySelectorAll(".book .spread .folio").length, foot: document.querySelectorAll(".book .spread .foot").length, cur: document.querySelector(".book .strip .mini.cur, .book .strip .mini[aria-current]")?.dataset.spread, want: ${JSON.stringify(numbered?.id ?? null)} })`)));
      await d.shot(`${process.env.TEMP}\\c1-folios.png`);
      const first = await d.evaluate(BOX(".ts input.num[title^='The number the book']"));
      await d.clickAt(first.x, first.y);
      await d.key("a", { modifiers: 2 });
      await d.type("11", 30);
      await d.key("Tab");
      book = await poll(async () => {
        const b = await lay();
        return b.folios.start === 11 && b;
      });
      check("First page is 11 counts the numbers on from 11", !!book, book?.folios);
      const shown = await d.evaluate(`(() => { const s = [...document.querySelectorAll(".book .stage .spread .folio")].map((e) => e.textContent.trim()); return s; })()`);
      check("the book window shows them so", shown.length > 0 && shown.every((t) => Number(t) >= 11), { shown, pages: numbered?.pages });
      check("both kept together", book && book.folios.at === "top");
      await d.click(".ts .buttons button", "Close");
      check("closing Text styles restores focus to Book setup", await when(`document.activeElement?.textContent?.includes('Book setup')`));
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
