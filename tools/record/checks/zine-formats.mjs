// A zine (#173): + Book asks for a zine or a photo book. Makes a project of 7 photos and an A5
// zine of it; the bar counts its pages and says how many a stapled booklet lacks, adds the
// blank page, takes it out, shows the pages too many. The next + Book starts on a zine; Format…
// brings a size's margins; a book from before the setting says only its pages. Real mouse and
// key input; the project made is taken away at the end. Expected: every step ok and "ALL OK".
// Leaves $env:TEMP\c1-zine-*.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/zine-formats.mjs --port 9239
export default {
  name: "check-zine-formats",
  title: "Zine formats and the page count",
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
        const p = await inv("project_create", { name: "Check zine " + new Date().toISOString().slice(0, 19) });
        const rows = (await inv("query", { filter: {}, options: { limit: 40, offset: 0 } })).rows;
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const keys = (await inv("project_doc", { version: p.current })).doc.pool.map((e) => e.photo.key);
        const slots = keys.slice(0, 7).map((k) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [k], chosen: k }, note: "" }));
        const section = (await inv("project_doc", { version: p.current })).doc.sequence.sections[0].id;
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [{ op: "insert_slots", section, after: null, slots }] });
        localStorage.setItem("project", p.id);
        return { id: p.id, of: slots.length };
      })()`);
      project = setup.id;
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      const chip = () => d.evaluate(`document.querySelector(".book .chip.fit")?.textContent.trim() ?? null`);
      const on = (label) => d.evaluate(`document.querySelector('.confirm [aria-label=${JSON.stringify(label)}] .on')?.innerText.split("\\n")[0] ?? null`);
      const shown = () => when(`document.querySelectorAll(".book .stage .spread [data-frame]").length > 0`);
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm .kinds button", "Zine");
      check("+ Book starts on a photo book, 24×30, glued", (await on("Kind of book")) === "Photo book" && (await on("Page size")) === "24×30 portrait" && (await on("Binding")) === "Glued", [await on("Kind of book"), await on("Page size"), await on("Binding")]);
      await d.type("Zine", 10);
      await d.click(".confirm .kinds button", "Zine");
      check("a zine: A5, stapled", await when(`document.querySelector('.confirm [aria-label="Page size"] .on')?.textContent === "A5"`) && (await on("Binding")) === "Stapled");
      await d.shot(process.env.TEMP + "\\c1-zine-new.png");
      await d.click(".confirm .buttons button", "Create");
      await shown();
      const edition = (await inv("project_editions", { id: project }))[0].id;
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let b = await lay();
      check("the book is made so, its margins fitting", b.format.width === 148 && b.format.height === 210 && b.format.margins.inner === 13 && b.fastening === "stapled", [b.format, b.fastening]);
      check("the bar says a page lacks", b.page_count === 7 && (await chip()) === "7 pages · 1 more for a stapled booklet + cover ▾", [b.page_count, await chip()]);
      check("the count stands in the book's bar", await d.evaluate(`(() => { const a = document.querySelector(".book .chip.fit").getBoundingClientRect(), b = document.querySelector(".book .top").getBoundingClientRect(); return a.top >= b.top && a.bottom <= b.bottom && a.left < innerWidth / 2; })()`));
      const menu = async (item) => {
        await d.click(".book .chip.fit");
        await d.waitFor("[role=menuitem]", item);
        await d.shot(process.env.TEMP + "\\c1-zine-count.png");
        await d.click("[role=menuitem]", item);
      };
      await menu("Show the last 3 pages");
      check("the pages too many are shown", await when(`document.querySelector(".book .strip .mini.on .label")?.textContent.includes("5")`), await d.evaluate(`document.querySelector(".book .strip .mini.on .label")?.textContent`));
      await menu("Add 1 blank page");
      check("with a blank page added the booklet is whole", await when(`document.querySelector(".book .chip.fit")?.textContent.trim() === "8 pages · 2 sheets ✓ + cover ▾"`), await chip());
      b = await lay();
      check("the last spread is called by its one page", (await d.evaluate(`[...document.querySelectorAll(".book .strip .mini[data-spread] .label")].at(-1).textContent.trim()`)) === "p. 8");
      check("the blank page is the last", b.page_count === 8 && !!b.spreads.at(-1).sides[0].insert, b.page_count);
      const plan = await inv("project_edition_layout", { edition });
      check("the empty page beside it is not counted", plan.book.spreads.at(-1).pages[1] === 9 && plan.book.spreads.at(-1).sides[1].auto, plan.book.spreads.at(-1).pages);
      await menu("Take out the blank page");
      check("and taken out again", await when(`document.querySelector(".book .chip.fit")?.textContent.startsWith("7 pages")`), await chip());
      await d.click(".book .tools button", "Book setup");
      await d.click('.book .settings [aria-label="First page"] button', "Left");
      check("starting on the left, the blank page before it counts", await when(`document.querySelector(".book .chip.fit")?.textContent.trim() === "7 pages · 2 sheets ✓ + cover ▾"`), await chip());
      // The last spread changed by hand: its empty right page is still no page of the book.
      const act = (actions) => inv("project_edition_act", { edition, actions, label: "check" });
      const end = (await lay()).spreads.at(-1);
      const photo = end.frames.find((f) => f.content.type === "slot");
      await act([{ action: "move_frame", spread: end.id, frame: photo.id, rect: { ...photo.rect, x: photo.rect.x + 0.01 } }]);
      b = await lay();
      check("a last spread changed by hand counts the same pages", b.spreads.at(-1).pinned && b.page_count === 7, [b.spreads.at(-1).pinned, b.page_count]);
      await act([{ action: "insert_page", near: { type: "slot", slot: photo.content.slot }, place: "after", kind: "blank" }]);
      b = await lay();
      check("a blank page added goes on its empty page", b.page_count === 8 && !!b.spreads.at(-1).sides[1].insert, b.page_count);
      await inv("project_edition_undo", { edition });
      await inv("project_edition_undo", { edition });
      await d.click('.book .settings [aria-label="First page"] button', "Right");
      await d.click('.book .settings [aria-label="Binding"] button', "Glued");
      check("glued, pages come in twos", await when(`document.querySelector(".book .chip.fit")?.textContent.trim() === "7 pages · 1 more: leaves have two pages + cover ▾"`), await chip());
      await d.shot(process.env.TEMP + "\\c1-zine-setup.png");
      await d.click(".book .settings button", "Format…");
      await d.click(".book .format .presets button", "30×30");
      await d.click(".book .format .buttons button", "Apply");
      b = (await poll(async () => { const x = await lay(); return x.format.width === 300 && x; })) || (await lay());
      check("a size in Format… brings its margins", b.format.margins.inner === 20 && b.format.margins.bottom === 26, b.format);
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm .kinds button", "Zine");
      check("the next + Book starts on the choice made last", (await on("Kind of book")) === "Zine" && (await on("Page size")) === "A5");
      await d.key("Escape");
      const old = (await inv("project_edition_create", { id: project, name: "Older", version: null })).edition;
      await d.evaluate(`localStorage.setItem("project-tab:" + ${JSON.stringify(project)}, ${JSON.stringify(old)}); location.reload()`);
      await d.sleep(1500);
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0`, timeout: 120000 });
      check("a book from before says only its pages", (await chip()) === null && (await d.evaluate(`document.querySelector(".book .top").textContent.includes("7 pages")`)));
    } finally {
      await d.evaluate(keptSettings === null ? `localStorage.removeItem("settings")` : `localStorage.setItem("settings", ${JSON.stringify(keptSettings)})`).catch(() => {});
      if (project) await inv("project_delete", { id: project }).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
