// The cover of a book (#221). Makes a project of 6 photos and a zine of it with a cover: the
// strip starts with the front and ends with the back, the inner pages on the first spread and
// after the last; words, another photo, a crop, a layout, a look, each undone by Ctrl+Z; the
// arrows go through it; Off and On in Book setup; the export's pages take it. Real mouse and
// key input; the project made is taken away at the end. Expected: every step ok and "ALL OK".
// Leaves $env:TEMP\c1-cover-*.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/book-cover.mjs --port 9239
export default {
  name: "check-book-cover",
  title: "The cover of a book",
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
        const p = await inv("project_create", { name: "Check cover " + new Date().toISOString().slice(0, 19) });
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
      const coverOn = () => d.evaluate(`document.querySelector('.confirm [aria-label="Cover"] .on')?.textContent`);
      check("a photo book starts without a cover", (await coverOn()) === "Off", await coverOn());
      await d.type("Taxis", 10);
      await d.click(".confirm .kinds button", "Zine");
      check("a zine starts with one", await when(`document.querySelector('.confirm [aria-label="Cover"] .on')?.textContent === "On"`));
      await d.shot(process.env.TEMP + "\\c1-cover-new.png");
      await d.click(".confirm .buttons button", "Create");
      await when(`document.querySelectorAll(".book .strip .mini").length > 3`);
      const edition = (await inv("project_editions", { id: project }))[0].id;
      const cover = async () => (await inv("project_edition_layout", { edition })).view.doc.layout.cover ?? null;
      const until = (test) => poll(async () => { const c = await cover(); return test(c) && (c ?? true); });
      const minis = () => d.evaluate(`[...document.querySelectorAll(".book .strip .mini")].map((m) => m.dataset.covers ?? m.querySelector(".label").textContent.trim())`);
      let m = await minis();
      check("the front is first in the strip, the back last", m[0] === "Front cover" && m.at(-1) === "Back cover", m);
      check("6 pages end on a left page, so the inside back faces page 6", m.length === 6 && (await d.evaluate(`!!document.querySelectorAll(".book .strip .mini[data-spread]")[3].querySelector("[data-inner=inside_back]")`)), m);
      check("the cover is not counted", await d.evaluate(`document.querySelector(".book .chip.fit").textContent.trim() === "6 pages · 2 more for a stapled booklet + cover ▾"`), await d.evaluate(`document.querySelector(".book .chip.fit").textContent`));

      await d.click('.book .strip .mini[data-covers="Front cover"]');
      check("the front shows the book's name over its first photo", await when(`document.querySelector('.stage [data-cover="front"] .words')?.innerText.trim() === "Taxis" && !!document.querySelector('.stage [data-cover="front"] .ph img')`));
      await d.shot(process.env.TEMP + "\\c1-cover-front.png");
      const words = async (page) => {
        const p = await d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="${page}"] [data-text="-1"] span').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
        await d.clickAt(...p);
        await d.sleep(600);
        await d.key("Enter");
        return when(`document.activeElement?.matches('.stage [data-cover="${page}"] [contenteditable]') ?? false`);
      };
      check("the words are typed in their place", await words("front"));
      await d.type("Hong Kong", 10);
      await d.key("Enter");
      check("its words can be typed", (await until((c) => c.front.text === "Hong Kong")) && (await when(`document.querySelector('.stage [data-cover="front"] .words').innerText.trim() === "Hong Kong"`)), await cover());
      await d.key("Escape"); // the words stay picked, and the arrows would move them
      await d.key("ArrowRight");
      const into = await when(`!!document.querySelector(".stage [data-frame]")`);
      await d.key("ArrowLeft");
      check("then the arrows go into the book and back", into && (await when(`!!document.querySelector('.stage [data-cover="front"]')`)));
      await d.click(".book .bar button", "Choose photo");
      await d.waitFor(".book .photos .pick");
      await d.shot(process.env.TEMP + "\\c1-cover-photos.png");
      check("any photo of the project is offered", (await d.evaluate(`document.querySelectorAll(".book .photos .pick").length`)) === setup.keys.length);
      await d.evaluate(`document.querySelectorAll(".book .photos .pick")[2].click()`);
      check("another photo is taken", await until((c) => c.front.photo === setup.keys[2]), await cover());
      await d.click(".book .bar button", "Crop");
      await when(`!!document.querySelector(".stage .photo.cropping")`);
      const at = await d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="front"]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height * 0.7]; })()`);
      await d.wheel(at[0], at[1], -400);
      await d.drag(at[0], at[1], at[0] - 60, at[1]);
      await d.key("Enter");
      const cropped = await until((c) => c.front.crop?.crop.zoom > 1);
      const zoom = cropped?.front.crop.crop.zoom;
      await d.click(".book .bar button", "Crop");
      await when(`!!document.querySelector(".stage .photo.cropping")`);
      await d.key("+");
      await d.key("ArrowLeft");
      await d.click(".book .bar .tp", "Whole photo");
      const whole = await until((c) => c.front.layout === "whole");
      const laid = (await inv("project_edition_layout", { edition })).book.cover.pages[0];
      check("a crop being made is kept when the layout changes, and a whole photo is whole", whole?.front?.crop.crop.zoom > zoom && laid.photo.crop === null, [zoom, whole, laid]);
      await d.click(".book .bar .tp", "Photo and title");
      await until((c) => c.front.layout === "photo_title");
      await d.click(".book .bar button", "Crop");
      await when(`!!document.querySelector(".stage .photo.cropping")`);
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z ends a crop being made", (await until((c) => c.front.layout === "whole")) && !(await d.evaluate(`!!document.querySelector(".stage .photo.cropping")`)), await cover());
      await d.key("y", { modifiers: 2 });
      await until((c) => c.front.layout === "photo_title");
      check("its photo can be cropped", !!cropped && cropped.front.crop.key === setup.keys[2], await cover());
      check("a click on the photo picks the page", await d.evaluate(`!!document.querySelector(".book .bar .tp")`));
      await d.click('.stage [data-cover="front"] .words span');
      check("the words open the text bar", await when(`!!document.querySelector(".book .textbar, .book [aria-label*='Words of the front']")`));
      await d.shot(process.env.TEMP + "\\c1-cover-text.png");

      // The words dragged down the page, then texts added.
      const boxOf = (n) => d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="front"] [data-text="${n}"] span').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
      const pageH = await d.evaluate(`document.querySelector('.stage [data-cover="front"]').getBoundingClientRect().height`);
      const was = await boxOf(-1);
      await d.drag(was.x, was.y, was.x, was.y + pageH * 0.5, { ms: 300 });
      const put = await until((c) => c.front.at);
      const is = await boxOf(-1);
      check("the words are dragged down the page", !!put && Math.abs(is.y - was.y - pageH * 0.5) < pageH * 0.03 && Math.abs(is.x - was.x) < 4, [put?.front?.at, was, is]);
      await d.key("ArrowUp", { modifiers: 8 });
      const up = await until((c) => c.front.at.y < put.front.at.y);
      check("the arrows move them, Shift by 5 mm", Math.abs((put.front.at.y - (up?.front?.at.y ?? 0)) * 210 - 5) < 0.01, [put.front.at, up?.front?.at]);
      await d.click(".book .ebar button", "Put back");
      check("Put back: where the layout has them", await until((c) => !c.front.at), await cover());
      await d.key("Escape");
      const top = () => d.evaluate(`document.querySelector('.stage [data-cover="front"]').getBoundingClientRect().top`);
      const unpicked = await top();
      await d.key("t");
      await when(`!!document.querySelector(".stage .tool")`);
      const spot = await d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="front"]').getBoundingClientRect(); return [r.left + r.width * 0.4, r.top + r.height * 0.3]; })()`);
      await d.clickAt(...spot);
      await when(`document.activeElement?.matches(".stage .tool [contenteditable]") ?? false`);
      await d.type("No. 1", 10);
      await d.key("Enter");
      const put1 = await until((c) => c.front.more?.[0].text === "No. 1");
      check("T and a click: a text is typed there", !!put1 && Math.abs(put1.front.more[0].at.x - 0.4) < 0.02 && Math.abs(put1.front.more[0].at.y - 0.3) < 0.04, await cover());
      await d.waitFor('.stage [data-text="0"] [data-handle]', null);
      const row = await d.evaluate(`["Text", "As its kind"].map((t) => { const r = [...document.querySelectorAll(".book .ebar button")].find((b) => b.textContent.trim().endsWith(t))?.getBoundingClientRect(); return r && r.top + r.height / 2; })`);
      check("its look is set beside the text tool, in one row", Math.abs(row[0] - row[1]) < 4, row);
      check("the cover's layouts stay below", await d.evaluate(`!!document.querySelector(".book .bar .tp")`));
      check("the page does not move when a text is picked", (await top()) === unpicked, [await top(), unpicked]);
      await d.click(".textbar button", "Off");
      check("a box behind the words, dark under white ones", await until((c) => c.front.more[0].style.back === "#000000b3"), await cover());
      await d.click(".book .fp .current");
      await d.sleep(800);
      const fonts = await d.evaluate(`(() => { const p = document.querySelector(".fp .pop"); const r = p.getBoundingClientRect(); const o = [...p.querySelectorAll(".opt")]; return { inside: r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth, field: p.querySelector(".find").offsetHeight, least: Math.min(...o.map((x) => x.offsetHeight)), n: o.length }; })()`);
      check("the font list is whole: a one-line field, every name readable", fonts.inside && fonts.field < 40 && fonts.least >= 24 && fonts.n > 5, fonts);
      await d.shot(process.env.TEMP + "\\c1-cover-fonts.png");
      await d.key("Escape");
      const added = await boxOf(0);
      await d.drag(added.x, added.y, added.x - 40, added.y + pageH * 0.3, { ms: 300 });
      check("and dragged where it is wanted", await until((c) => c.front.more[0].at.y > 0.55), await cover());
      const grip = await d.evaluate(`(() => { const r = document.querySelector('.stage [data-text="0"] [data-handle="e"]').getBoundingClientRect(); return [r.left + 5, r.top + 5]; })()`);
      const wide = (await cover()).front.more[0].at.w;
      await d.drag(grip[0], grip[1], grip[0] - 30, grip[1], { ms: 300 });
      check("its box is made narrower", await until((c) => c.front.more[0].at.w < wide), await cover());
      await d.shot(process.env.TEMP + "\\c1-cover-added.png");
      await d.key("Delete");
      check("Delete takes it out", await until((c) => !c.front.more), await cover());
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z puts it back", await until((c) => c.front.more?.[0].text === "No. 1"), await cover());

      await d.click('.book .strip .mini[data-covers="Back cover"]');
      await d.click(".book .bar .tp", "Whole photo");
      const back = await until((c) => c.back.layout === "whole");
      check("the back takes a layout, the front stays", back?.front?.text === "Hong Kong" && (await when(`!!document.querySelector('.stage [data-cover="back"] .ph img')`)), await cover());
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z takes it back", await until((c) => c.back.layout === "blank"), await cover());

      // One photo across the back and the front, from the back's bar.
      await d.click(".book .bar .tp", "Around the cover");
      const both = `document.querySelectorAll('.stage [data-cover="back"] .ph img:not(.sharp), .stage [data-cover="front"] .ph img:not(.sharp)')`;
      check("around the cover: both pages show the front's photo", (await until((c) => c.front.layout === "around" && c.back.layout === "blank")) && (await when(`${both}.length === 2 && ${both}[0].src === ${both}[1].src`)), await cover());
      check("its halves meet at the fold", await d.evaluate(`(() => { const r = [...document.querySelectorAll('.stage [data-cover] .ph')].map((x) => x.getBoundingClientRect()); return r.length === 2 && Math.abs(r[0].left - r[1].left) < 1 && Math.abs(r[0].width - r[1].width) < 1; })()`));
      await d.shot(process.env.TEMP + "\\c1-cover-around.png");
      await d.click(".book .bar button", "Crop");
      await when(`document.querySelectorAll(".stage .photo.cropping").length === 2`);
      const zoomed = (await cover()).front.crop?.crop.zoom ?? 1;
      await d.key("+");
      await d.key("Enter");
      check("a crop from the back is the front's", await until((c) => c.front.crop?.crop.zoom > zoomed && !c.back.crop), await cover());
      await d.click(".book .bar .tp", "Blank");
      check("another layout on the back ends it", await until((c) => c.front.layout === "photo_title" && c.back.layout === "blank"), await cover());

      const shown = () => d.evaluate(`document.querySelector(".book .strip .mini.on")?.dataset.covers ?? document.querySelector(".book .strip .mini.on .label")?.textContent.trim()`);
      await d.key("Home");
      check("Home goes to the front", await when(`document.querySelector(".book .strip .mini.on")?.dataset.covers === "Front cover"`), await shown());
      await d.key("ArrowRight");
      check("→ opens the book: the inside front beside page 1", await when(`!!document.querySelector('.stage [data-cover="inside_front"]') && !!document.querySelector(".stage [data-frame]")`), await shown());
      await d.shot(process.env.TEMP + "\\c1-cover-first.png");
      await d.click('.stage [data-cover="inside_front"]');
      await d.click(".book .bar .tp", "Full (bleed)");
      check("an inner page is not offered Around the cover", !(await d.evaluate(`document.querySelector(".book .bar").innerText.includes("Around")`)));
      check("the inside front is laid out in its place", await until((c) => c.inside_front.layout === "full"), await cover());
      await d.click(".book .bar .tp", "Title only");
      await until((c) => c.inside_front.layout === "title");
      await words("inside_front");
      await d.type("Inside", 10);
      await d.click(".stage [data-frame]");
      check("words typed are kept by a click on the page beside", await until((c) => c.inside_front.text === "Inside"), await cover());
      const book = async () => (await inv("project_edition_layout", { edition })).book;
      const first = (await book()).spreads[0].slots[0];
      await inv("project_edition_act", { edition, actions: [{ action: "insert_page", near: { type: "slot", slot: first }, place: "before", kind: "blank" }], label: "check" });
      await d.evaluate(`location.reload()`);
      await d.sleep(1500);
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .strip .mini").length > 3`, timeout: 60000 });
      await d.click('.book .strip .mini[data-spread]');
      // Near its corner: its words are in the middle.
      const corner = await d.evaluate(`(() => { const r = document.querySelector('.stage [data-cover="inside_front"]').getBoundingClientRect(); return [r.left + 12, r.top + 12]; })()`);
      await d.clickAt(...corner);
      const pages = (await book()).page_count;
      await d.key("Delete");
      await d.sleep(500);
      check("Delete on the inside front leaves the page beside it", pages === 7 && (await book()).page_count === 7, pages);
      await d.click(".book .bar button", "The page beside it");
      check("and the page beside it is a click away", await when(`!!document.querySelector(".book .templates")`));
      await d.key("End");
      check("End goes to the back", await when(`document.querySelector(".book .strip .mini.on")?.dataset.covers === "Back cover"`), await shown());

      await d.click(".book button", "Export…");
      const sheets = await when(`document.querySelector(".export, [role=dialog]")?.innerText`);
      await d.shot(process.env.TEMP + "\\c1-cover-export.png");
      check("the export opens on it", !!sheets, sheets);
      await d.key("Escape");

      await d.click(".book .tools button", "Book setup");
      await d.click('.book .settings [aria-label="Cover"] button', "Off");
      check("Off takes the cover away", (await until((c) => c === null)) && (await when(`!document.querySelector(".book .strip [data-covers]")`)), await cover());
      await d.click('.book .settings [aria-label="Cover"] button', "On");
      check("On puts a new one round the book", await until((c) => c?.front.layout === "photo_title"), await cover());
      await d.shot(process.env.TEMP + "\\c1-cover-setup.png");
    } finally {
      await d.evaluate(keptSettings === null ? `localStorage.removeItem("settings")` : `localStorage.setItem("settings", ${JSON.stringify(keptSettings)})`).catch(() => {});
      if (project) await inv("project_delete", { id: project }).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
