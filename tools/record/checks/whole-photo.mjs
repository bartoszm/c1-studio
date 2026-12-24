// Whole-photo layouts (#176). Makes a project of landscape and portrait photos (one slot a
// stack of both) and a book of it. A new book is on Whole photo: every frame has its photo's
// shape, so nothing is cut, on 24×30 and on A5. From the layout bar, "3 wide" and "4 in a
// column" pull the next photos in, whole too. `]` shows the alternate of the other
// orientation and the frame turns with it. A frame nudged pins the spread, the photos still
// whole; Margin fills the page again. Real mouse and key input; the project made is taken
// away at the end. Expected: every step ok and "ALL OK". Leaves $env:TEMP\c1-whole-*.png
// and c1-whole.pdf.
//
// usage: node tools/record/drive.mjs tools/record/checks/whole-photo.mjs --port 9239
export default {
  name: "check-whole-photo",
  title: "Whole-photo layouts",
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
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    let project = null;
    try {
      await d.evaluate(`${JSON.stringify(ROOM)}.forEach((k) => localStorage.setItem(k, "1")); location.reload()`);
      await d.sleep(1500);
      await d.waitFor("nav.tabs button", "Photos", { timeout: 120000 });
      await d.settle();
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const p = await inv("project_create", { name: "Check whole photo " + new Date().toISOString().slice(0, 19) });
        const wide = [], tall = [];
        for (let offset = 0; offset < 4000 && (wide.length < 10 || tall.length < 8); offset += 200) {
          const rows = (await inv("query", { filter: {}, options: { limit: 200, offset } })).rows;
          await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
          const keys = (await inv("project_doc", { version: p.current })).doc.pool.map((e) => e.photo.key);
          wide.length = tall.length = 0;
          for (const f of await inv("project_book_photos", { keys })) {
            if (!f.shown) continue;
            const a = f.shown[0] / f.shown[1];
            if (a > 1.3) wide.push(f.key); else if (a < 0.8) tall.push(f.key);
          }
        }
        const slot = (...stack) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack, chosen: stack[0] }, note: "" });
        const slots = [slot(wide[0]), slot(wide[1], tall[0]), slot(tall[1])];
        for (let i = 0; i < 6; i++) slots.push(slot(wide[2 + i]), slot(tall[2 + i]));
        const section = (await inv("project_doc", { version: p.current })).doc.sequence.sections[0].id;
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [{ op: "insert_slots", section, after: null, slots }] });
        localStorage.setItem("project", p.id);
        return { id: p.id, stacked: slots[1].id, found: [wide.length, tall.length] };
      })()`);
      project = setup.id;
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Whole", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: project }))[0].id;
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      const isPhoto = (f) => f.content.type === "slot" && f.key;
      const shown = new Map();
      /** The photos of `b` whose frame has not their shape (by more than half a percent). */
      const cut = async (b, only = () => true) => {
        const frames = b.spreads.flatMap((s) => s.frames).filter((f) => isPhoto(f) && only(f));
        const keys = frames.map((f) => f.key).filter((k) => !shown.has(k));
        if (keys.length) for (const p of await inv("project_book_photos", { keys })) shown.set(p.key, p.shown[0] / p.shown[1]);
        const off = (f) => Math.abs((f.rect.w * b.format.width) / (f.rect.h * b.format.height) / shown.get(f.key) - 1);
        return { of: frames.length, bad: frames.filter((f) => off(f) > 0.005).map((f) => [f.key, off(f)]) };
      };
      let b = await lay();
      let c = await cut(b);
      check("a new book is on Whole photo", b.default_layout === "whole", b.default_layout);
      check("nothing is cut on 24×30", c.of === 15 && !c.bad.length, c);
      const drawn = await d.evaluate(`(() => { const s = document.querySelector(".book .stage .spread"); return [...s.querySelectorAll(".frame.photo .clip")].every((e) => { const p = e.querySelector(".ph").getBoundingClientRect(), r = e.getBoundingClientRect(); return Math.abs(p.width - r.width) < 1.5 && Math.abs(p.height - r.height) < 1.5; }); })()`);
      check("the window draws all of each photo", drawn);

      const go = async (i) => {
        const id = JSON.stringify(b.spreads[i].id);
        await d.click(`.book .strip .mini[data-spread=${id}]`);
        await when(`document.querySelector(".book .strip .mini.on")?.dataset.spread === ${id}`);
      };
      await go(1);
      await d.shot(process.env.TEMP + "\\c1-whole-1.png");
      // The stack's other photo, by `]`: the frame turns with it.
      const stackedIn = (x) => x.spreads.flatMap((s) => s.frames).find((f) => isPhoto(f) && f.content.slot === setup.stacked);
      const was = stackedIn(b);
      const at = b.spreads.findIndex((s) => s.frames.some((f) => f.id === was.id));
      await go(at);
      await d.click(`.book .stage [data-frame="${was.id}"]`);
      await d.key("]");
      b = (await poll(async () => { const x = await lay(); return stackedIn(x).key !== was.key && x; })) || b;
      const now = stackedIn(b);
      c = await cut(b);
      check("the alternate of the other orientation turns the frame", now.rect.h > was.rect.h && !c.bad.length, { was: was.rect, now: now.rect, c });

      // Layouts of several whole photos.
      for (const [name, id, n] of [["3 wide", "three_wide", 3], ["4 in a column", "four_column", 4]]) {
        await go(2);
        await d.click(".book .templates .seg button", "left");
        await d.click(".book .templates .tp", name);
        b = (await poll(async () => { const x = await lay(); return x.spreads[2].template[0] === id && x; })) || (await lay());
        const s = b.spreads[2];
        c = await cut(b);
        check(`${name}: ${n} photos on the page, all whole`, s.template[0] === id && s.sides[0].slots.length === n && !c.bad.length, { template: s.template, c });
        await when(`document.querySelectorAll(".book .stage .frame.photo").length > ${n - 1}`);
        await d.sleep(400);
        check(`${name}: every caption has room`, !(await d.evaluate(`!!document.querySelector(".book .stage .capf.over")`)));
        await d.shot(process.env.TEMP + `\\c1-whole-${id}.png`);
      }

      // A nudge pins the spread, the photos still whole.
      const f = b.spreads[at].frames.find(isPhoto);
      const sid = b.spreads[at].id;
      await go(at);
      await d.click(`.book .stage [data-frame="${f.id}"]`);
      await d.key("ArrowDown");
      b = (await poll(async () => { const x = await lay(); return x.spreads.find((s) => s.id === sid)?.pinned && x; })) || (await lay());
      c = await cut(b);
      check("a nudge pins the spread and cuts nothing", b.spreads.find((s) => s.id === sid)?.pinned && !c.bad.length, c);
      // The stack's landscape photo again, on the pinned spread.
      const upright = stackedIn(b);
      await d.click(`.book .stage [data-frame="${upright.id}"]`);
      await d.key("]");
      b = (await poll(async () => { const x = await lay(); return stackedIn(x).key !== upright.key && x; })) || (await lay());
      c = await cut(b);
      check("another alternate on a pinned spread is whole too", stackedIn(b).key !== upright.key && b.spreads.find((s) => s.id === sid)?.pinned && !c.bad.length, c);
      await d.shot(process.env.TEMP + "\\c1-whole-pinned.png");
      await d.key("z", { modifiers: 2 });
      await poll(async () => stackedIn(await lay()).key === upright.key);
      check("Ctrl+Z puts the photo and its frame back", JSON.stringify(stackedIn(await lay()).rect) === JSON.stringify(upright.rect));
      await d.key("z", { modifiers: 2 });
      await poll(async () => !(await lay()).spreads.some((s) => s.pinned));

      // A5, then Margin: fills the page again.
      const m = { outer: 10, inner: 12, top: 11, bottom: 16 };
      await inv("project_edition_act", { edition, actions: [{ action: "set_format", format: { width: 148, height: 210, bleed: 3, margins: m } }], label: "A5" });
      c = await cut(await lay());
      check("nothing is cut on A5", !c.bad.length, c);
      // The export lays the book out with the same shapes: see the PDF it leaves.
      const preset = { format: "pdf", form: "folder", layout: "singles", paper: "a4", clear_edge: false, bleed: false, folios: true };
      const done = await inv("project_edition_export", { edition, preset, finals: null, path: process.env.TEMP + "\\c1-whole.pdf" });
      check("the book is exported", !!done, done);
      console.log("a5", JSON.stringify((await lay()).spreads.flatMap((s) => s.frames).filter(isPhoto).map((f) => [+(f.rect.w * 148).toFixed(1), +(f.rect.h * 210).toFixed(1)])));
      await d.click(".book .tools button", "Book setup");
      await d.waitFor(".book .settings .seg button", "Whole photo");
      await d.click(".book .settings .seg button", "Margin");
      b = (await poll(async () => { const x = await lay(); return x.default_layout === "margin" && x; })) || (await lay());
      c = await cut(b);
      check("Margin fills the page as before", b.default_layout === "margin" && c.bad.length > 0, c);
      await d.click(".book .settings .buttons button", "Done");
    } finally {
      if (project) await inv("project_delete", { id: project }).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
