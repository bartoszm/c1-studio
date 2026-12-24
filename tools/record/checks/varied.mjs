// Varied by the photos' shapes, and the mark on photos cut a lot (#176). Makes a project of
// landscape and portrait photos and a book of it. Book setup offers Varied, not the older
// one; picked, the photo pages take Whole photo, Window or Full by their photos' shapes and
// nothing is marked. On Margin the landscape photos have a "✂ N%" mark on the spread and in the
// strip, the share the layout's numbers give; a crop set by hand takes the mark away, and an
// older book's Varied shows as "Varied (classic)" until another is picked. Real mouse and key
// input; the project made is taken away at the end. Expected: every step ok and "ALL OK".
// Leaves $env:TEMP\c1-varied*.png.
//
// usage: node tools/record/drive.mjs tools/record/checks/varied.mjs --port 9239
export default {
  name: "check-varied",
  title: "Varied by shape and the crop mark",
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
        const p = await inv("project_create", { name: "Check varied " + new Date().toISOString().slice(0, 19) });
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
      await d.type("Varied", 10);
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
      const go = async (i) => {
        const id = JSON.stringify(b.spreads[i].id);
        await d.click(`.book .strip .mini[data-spread=${id}]`);
        await when(`document.querySelector(".book .strip .mini.on")?.dataset.spread === ${id}`);
        await d.sleep(300);
      };
      const offered = () => d.evaluate(`[...document.querySelectorAll('.book .settings [aria-label="Default layout"] button')].map((e) => e.textContent.trim())`);
      const pick = async (name, id) => {
        await d.click(".book .tools button", "Book setup");
        await d.waitFor(".book .settings .seg button", "Whole photo");
        const names = await offered();
        if (name) {
          await d.click('.book .settings [aria-label="Default layout"] button', name);
          b = (await poll(async () => { const x = await lay(); return x.default_layout === id && x; })) || (await lay());
        }
        await d.click(".book .settings .buttons button", "Done");
        await d.sleep(300);
        return names;
      };
      const marks = () => d.evaluate(`({ spread: [...document.querySelectorAll(".book .stage .cutmark")].map((e) => e.textContent.trim()), strip: [...document.querySelectorAll(".book .strip .label .cut")].map((e) => e.textContent.trim()) })`);
      /** The photos of `b` cut by more than a quarter, by the layout's numbers. */
      const heavy = (s) => s.frames.filter(isPhoto).map((f) => {
        const r = (f.rect.w * b.format.width) / (f.rect.h * b.format.height) / shown.get(f.key);
        return 1 - Math.min(r, 1 / r);
      }).filter((c) => c > 0.25).map((c) => `✂ ${Math.round(c * 100)}%`);

      await cut(b);
      const names = await pick("Varied", "varied_by_shape");
      check("a new book is offered Varied, not the older ones", names.join() === "Whole photo,Margin,Full bleed,Window,Varied", names);
      const page = b.format.width / b.format.height;
      let turn = 0;
      const wrong = [];
      for (const s of b.spreads) for (const k of [0, 1]) {
        if (s.sides[k].key == null) continue;
        const f = s.frames.find((x) => isPhoto(x) && x.content.slot === s.sides[k].slots[0]);
        const a = shown.get(f.key);
        const t = turn++ % 4;
        const want = t === 1 && a >= 1.125 && a <= 2 ? "window" : t === 3 && Math.min(a / page, page / a) >= 0.75 ? "full" : "whole";
        if (s.template[k] !== want) wrong.push([s.sides[k].key, a, s.template[k], want]);
      }
      check("Varied goes by the photos' shapes", b.default_layout === "varied_by_shape" && turn === 15 && !wrong.length, { turn, wrong });
      let m = await marks();
      check("Varied cuts no photo a lot: no marks", !m.spread.length && !m.strip.length, m);
      await d.shot(process.env.TEMP + "\\c1-varied.png");

      await pick("Margin", "margin");
      const at = b.spreads.findIndex((s) => heavy(s).length);
      await go(at);
      m = await marks();
      check("on Margin a landscape photo's mark tells the share cut", m.spread.length && m.spread.join() === heavy(b.spreads[at]).join(), { m, want: heavy(b.spreads[at]) });
      check("the strip marks the spreads with such photos", m.strip.length === b.spreads.filter((s) => heavy(s).length).length, { m, of: b.spreads.length });
      await d.shot(process.env.TEMP + "\\c1-varied-marks.png");
      const visible = () => d.evaluate(`[...document.querySelectorAll(".book .cutmark, .book .strip .label .cut")].filter((e) => e.getClientRects().length).length`);
      await d.click(".book .tools button", "Preview");
      check("Preview shows no marks", await poll(async () => (await visible()) === 0), await visible());
      await d.click(".book .tools button", "Exit preview");
      check("and they are back after it", await poll(async () => (await visible()) > 0));
      // Fit is a crop set by hand.
      const f = b.spreads[at].frames.find((x) => isPhoto(x) && shown.get(x.key) > 1.3);
      await d.click(`.book .stage [data-frame="${f.id}"]`);
      await d.click(".book button.toggle", "Fit");
      check("a crop set by hand takes the mark away", await when(`!document.querySelector('.book .stage [data-frame="${f.id}"] .cutmark')`), await marks());

      // A book from before: on the older Varied, by its new name, until another is picked.
      await inv("project_edition_act", { edition, actions: [{ action: "set_default_layout", layout: "varied" }], label: "older" });
      await d.evaluate(`location.reload()`);
      await d.sleep(1500);
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0`, timeout: 120000 });
      const older = await pick("Whole photo", "whole");
      check("an older book's Varied is there as Varied (classic)", older.includes("Varied (classic)"), older);
      const after = await pick(null);
      check("once another is picked it is gone", !after.includes("Varied (classic)") && b.default_layout === "whole", after);
    } finally {
      if (project) await inv("project_delete", { id: project }).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
