// P4b of Projects: the book's spreads editor. Makes a project of 40 photos in two chapters
// (one slot a stack of two), makes a book with + Book (its tab opens), steps through
// the spreads by keys and by the strip, gives a page a layout of its own from the layout bar
// (P4c: it pulls the next photo in, pins nothing; a swap then pins it), moves a frame
// by a drag and by the arrows (pinned, the said line tells), resizes one by a corner, cancels
// drags (Esc, pointercancel) and sees a refused change put back, swaps two photos by Alt+drag
// and by Alt+←, picks a frame by Tab alone and undoes a nudge at once, crops in crop mode
// (Enter keeps it, Esc leaves it, a click outside keeps it, and none pins), shows another
// alternate with `]`, types a caption (the bar says whose it is; Save to C1 and Restore from
// C1 right after typing act on the words typed), moves a caption by its grip, changes the
// format by a preset (pinned spreads to review, one marked reviewed), undoes and redoes,
// resets a spread to its template, takes a chapter's title page out and puts it back (by
// the bar, the book bar's "changes vs story" chip, Delete and Ctrl+Z, and Chapter start: Continue
// in Book settings), sets the Default layout (Varied (by shape), Margin), picks several pages (Ctrl+click,
// Shift+click across spreads, the page menu's chapter pick) and gives them one layout in
// one change (Ctrl+Z, Book default, Esc), uses Layout ▸ in the page menu (Shift+F10) and
// sees a page's own layout dropped when a page put before it takes its number, renames
// the book from its tab's menu (the spread shown stays), and times
// opening the tab of a book of a 1000-slot version. Real mouse and key input on the page; the projects
// are made through the app's own calls. Only the test instance's library is written; the
// projects made, and the caption queued, are taken away at the end.
// Expected: every step ok, the timings, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/book.mjs --port 9239
const SAID = `document.querySelector(".projects .said")?.innerText ?? ""`;
const EBAR = `document.querySelector(".book .ebar")?.innerText ?? ""`;
const CUR = `document.querySelector(".book .strip .mini.on")?.dataset.spread ?? null`;
const SEL = `document.querySelector(".book .spread .sel")?.dataset.frame ?? null`;
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;
const FRAME = (id) => BOX(`.book .spread [data-frame="${id}"]`);
// Every call to the backend counted (and the acts apart, which can be refused on purpose).
// Tauri's `invoke` cannot be replaced (a read-only property); its calls go out as a `fetch`
// to the `ipc` protocol, counted here. Put back in `finally`, so nothing after this check
// runs on a patched fetch.
const PATCH = `(() => {
  if (window.__fetch) return;
  const real = (window.__fetch = window.fetch);
  Object.assign(window, { __calls: 0, __acts: 0, __inflight: 0, __refuse: 0 });
  window.fetch = function (url, ...rest) {
    const at = String(url?.url ?? url).match(/^\\w+:\\/\\/ipc\\.localhost\\/([^?#]+)/);
    if (!at) return real.call(this, url, ...rest);
    const cmd = decodeURIComponent(at[1]);
    window.__calls++;
    if (cmd === "project_edition_act") {
      window.__acts++;
      if (window.__refuse > 0) {
        window.__refuse--;
        return Promise.resolve(new Response(JSON.stringify("refused by the check"), { headers: { "Tauri-Response": "error", "Content-Type": "application/json" } }));
      }
    }
    window.__inflight++;
    return real.call(this, url, ...rest).finally(() => setTimeout(() => window.__inflight--, 0));
  };
})()`;
const UNPATCH = `(() => { if (window.__fetch) { window.fetch = window.__fetch; delete window.__fetch; } })()`;
const BUDGET_MS = 300;

export default {
  name: "check-book",
  title: "The book's spreads",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    await d.settle();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok: !!ok });
      console.log(JSON.stringify({ step, ok: !!ok, got }));
    };
    const inv = (cmd, args) => d.invoke(cmd, args);
    /** `fn` again until it gives something truthy, or the time is up (then its last answer). */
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
    /** No call to the backend on its way: what was sent has been read back. */
    const idle = () => when(`window.__inflight === 0`);
    const made = [];
    const queued = [];
    const ROOM = `["project-pairs", "side-off", "project-strip-off", "project-pool-off", "project-view", "book-guides-off"].forEach((k) => localStorage.removeItem(k))`;
    await d.evaluate(ROOM);
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    try {
      await d.evaluate(PATCH);
      // 40 photos in two chapters of 20; the third slot holds two photos, the second an alternate.
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 41 } })).rows;
        const p = await inv("project_create", { name: "Check book " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const keys = doc.pool.map((e) => e.photo.key);
        const slot = (stack) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack, chosen: stack[0] }, note: "" });
        const first = keys.slice(0, 20).map((k) => slot([k]));
        first[2] = slot([keys[2], keys[40]]);
        const second = crypto.randomUUID();
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Arrival" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots: first },
          { op: "add_section", id: second, title: "Harbour", after: doc.sequence.sections[0].id },
          { op: "insert_slots", section: second, after: null, slots: keys.slice(20, 40).map((k) => slot([k])) },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, version: p.current, stacked: first[2].id, alt: keys[40] };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Check book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0 && document.querySelectorAll(".book .strip .mini").length > 3` });
      const editions = await inv("project_editions", { id: setup.id });
      const edition = editions[0]?.id;
      check("a book is made with + Book, laying out the version open", editions.length === 1 && editions[0].version === setup.version, editions);
      const lay = () => inv("project_edition_layout", { edition });
      const spreadOf = async (id) => (await lay()).book.spreads.find((s) => s.id === id);
      const frameOf = async (sid, fid) => (await spreadOf(sid))?.frames.find((f) => f.id === fid);
      const said = () => d.evaluate(SAID);
      const saidLike = (re) => poll(async () => re.test(await said()));
      let book = await lay();
      check("the strip shows the book's spreads", book.book.spreads.length > 5, { spreads: book.book.spreads.length });

      const previewChanges = JSON.stringify(book.changes);
      await d.click(".book .tools button", /^Preview$/);
      check("preview leaves the navigator available without editing marks", await when(`!!document.querySelector(".book.previewing .stage[inert]") && !document.querySelector(".book .stage .ppi, .book .foot, .book .templates") && !!document.querySelector(".book .strip .mini")`));
      await d.click(".book .strip .mini");
      await d.key("Delete");
      await d.key("z", { modifiers: 2 });
      check("Preview ignores Delete and Ctrl+Z while its navigator stays live", JSON.stringify((await lay()).changes) === previewChanges);
      await d.key("Escape");
      check("Esc returns to the editor", await when(`!document.querySelector(".book.previewing") && !!document.querySelector(".book .templates")`));

      // Stepping through the spreads: → on the stage, and a click on the strip.
      const stage = await d.evaluate(BOX(".book .stage .spread"));
      await d.clickAt(stage.x, stage.bottom - 4);
      const was = await d.evaluate(CUR);
      await d.key("ArrowRight");
      const next = await when(`(${CUR}) === ${JSON.stringify(book.book.spreads[1].id)} && (${CUR})`);
      check("→ goes to the next spread", was === book.book.spreads[0].id && next === book.book.spreads[1].id, { was, next });
      await d.key("ArrowLeft");
      check("← goes back", await when(`(${CUR}) === ${JSON.stringify(book.book.spreads[0].id)}`));
      /** Shows spread `i` by its tile in the strip. */
      const show = async (i) => {
        const id = JSON.stringify(book.book.spreads[i].id);
        await d.evaluate(`(() => { const s = document.querySelector(".book .strip"); s.scrollLeft = ${i} * 142 - 200; s.dispatchEvent(new Event("scroll")); })()`);
        await when(`!!document.querySelector('.book .strip .mini[data-spread=${id}]')`);
        await d.click(`.book .strip .mini[data-spread=${id}]`);
        await when(`(${CUR}) === ${id} && !!document.querySelector(".book .stage .spread [data-frame]")`);
      };
      // A new book is on Whole photo (see whole-photo.mjs); the rest of this check works on
      // Margin pages, set in Book setup.
      const photosOn = (s) => s.frames.filter((f) => f.content.type === "slot" && f.key);
      const BAR = `document.querySelector(".book .templates")?.innerText ?? ""`;
      check("a new book lays out its photo pages as Whole photo", book.book.default_layout === "whole", book.book.default_layout);
      await d.click(".book .top button", "Book setup");
      await d.waitFor(".book .settings .seg button", "Whole photo");
      await d.click(".book .settings .seg button", "Margin");
      await poll(async () => (await lay()).book.default_layout === "margin");
      await d.click(".book .settings .buttons button", "Done");
      book = await lay();
      let at = book.book.spreads.findIndex((s) => !s.pinned && photosOn(s).length === 2 && !s.cover && s.template[0] === "margin" && s.template[1] === "margin" && s.sides[1].key != null);
      await show(at);
      check("a click on the strip shows that spread", (await d.evaluate(CUR)) === book.book.spreads[at].id, { at });

      // A page layout: "2 tall" on the right page, from the layout bar, is the page's own: it
      // pulls the next photo in, and pins nothing.
      const sid = book.book.spreads[at].id;
      const key1 = book.book.spreads[at].sides[1].key;
      await d.click(".book .templates .seg button", "right");
      check("the layout bar names the page shown", await when(`(${BAR}).includes("Layout · p.${key1}")`), await d.evaluate(BAR));
      await d.click(".book .templates .tp", "2 tall");
      let s = (await poll(async () => {
        const x = await spreadOf(sid);
        return x?.template[1] === "two_tall" && x.sides[1].own && x;
      })) || (await spreadOf(sid));
      check("a layout on a page is its own: two photos on it, the spread not pinned", s && !s.pinned && s.sides[1].key === key1 && photosOn(s).filter((f) => f.rect.x >= 1).length === 2, { template: s?.template, pinned: s?.pinned, side: s?.sides[1] });
      check("the said line tells of the photo pulled in", await saidLike(new RegExp(`^Layout “2 tall” on p\\.${key1}; 1 photo pulled in`)), await said());
      check("the bar marks the page's layout its own", await when(`!!document.querySelector(".book .templates .chip.own")`));
      check("changes vs story lists the page's layout", (await lay()).changes.some((c) => c.type === "page_layout" && c.page === key1 && c.template === "two_tall"), (await lay()).changes);

      // Swap: Alt+drag one photo onto the other.
      let [a, b] = photosOn(s).filter((f) => f.rect.x >= 1);
      const ka = a?.key;
      const kb = b?.key;
      await when(`!!document.querySelector('.book .spread [data-frame="${b.id}"]')`);
      const fa = await d.evaluate(FRAME(a.id));
      const fb = await d.evaluate(FRAME(b.id));
      await d.drag(fa.x, fa.y, fb.x, fb.y, { modifiers: 1 });
      const swapped = await poll(async () => (await frameOf(sid, a.id))?.key === kb && (await frameOf(sid, b.id))?.key === ka);
      check("Alt+drag onto another frame swaps the photos", swapped, { said: await said() });
      check("the said line tells of the swap", await saidLike(/^Swapped the photos/), await said());
      s = await spreadOf(sid);
      check("a swap pins the spread; the page's layout goes with it (no own layout left)", s?.pinned && s.template[1] === "two_tall" && !(await lay()).changes.some((c) => c.type === "page_layout" && c.page === key1), { template: s?.template, pinned: s?.pinned });
      check("the strip shows the pin", await when(`!!document.querySelector('.book .strip .mini[data-spread="${sid}"] .badge.pin')`));
      check("the bar offers Reset to template", await when(`(${EBAR}).includes("Reset to template")`));
      check("on a pinned spread the bar sets a Template", await when(`(${BAR}).startsWith("Template")`), await d.evaluate(BAR));
      // And back by the keys: the frame picked, Alt+← swaps it with the photo before it.
      await d.clickAt(fb.x, fb.y);
      await when(`(${SEL}) === ${JSON.stringify(b.id)}`);
      await d.key("ArrowLeft", { modifiers: 1 });
      check("Alt+← swaps a picked frame with the photo before it", await poll(async () => (await frameOf(sid, a.id))?.key === ka));

      // Move: a frame of an unpinned spread dragged pins it, with no call while dragged and
      // one when let go.
      // Its left page in Window first (a Margin photo is too big to move and resize on).
      book = await lay();
      at = book.book.spreads.findIndex((x, i) => i > at && !x.pinned && !x.cover && x.template[0] === "margin" && x.sides[0].key != null && x.sides[0].slots.length === 1);
      await show(at);
      const msid = book.book.spreads[at].id;
      await d.click(".book .templates .seg button", "left");
      await d.click(".book .templates .tp", "Window");
      await poll(async () => (await spreadOf(msid))?.template[0] === "window");
      book = await lay();
      at = book.book.spreads.findIndex((x) => x.id === msid);
      const mf = photosOn(book.book.spreads[at])[0];
      const box = await d.evaluate(FRAME(mf.id));
      await idle();
      const acts0 = await d.evaluate(`window.__acts`);
      await d.move(box.x, box.y);
      await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
      const calls0 = await d.evaluate(`window.__calls`);
      for (let i = 1; i <= 20; i++) {
        await d.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: box.x + i * 2, y: box.y + i, button: "left", buttons: 1 });
        await d.sleep(16);
      }
      const midDrag = await d.evaluate(`({ calls: window.__calls - ${calls0}, live: document.querySelector('.book .spread [data-frame="${mf.id}"]').getBoundingClientRect().x })`);
      await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x + 40, y: box.y + 20, button: "left", clickCount: 1 });
      s = await poll(async () => {
        const x = await spreadOf(msid);
        return x?.pinned && x;
      });
      const movedTo = s?.frames.find((f) => f.id === mf.id)?.rect;
      await idle();
      const acts = (await d.evaluate(`window.__acts`)) - acts0;
      check("the frame follows the pointer while dragged, with no call to the backend", Math.abs(midDrag.live - box.left) > 5 && midDrag.calls === 0, { midDrag, from: box.left });
      check("a frame moved by a drag pins its spread, by one change sent when let go", s?.pinned && movedTo && Math.abs(movedTo.x - mf.rect.x) > 0.005 && acts === 1, { from: mf.rect, to: movedTo, acts });
      check("the said line tells the frame moved and the spread is pinned", await saidLike(/Moved the frame.*pinned/), await said());
      // The arrows: 7 mm left (the drag may have taken it to the right edge), sent once.
      const before = movedTo;
      const mmLeft = async () => (before.x - ((await frameOf(msid, mf.id))?.rect.x ?? before.x)) * book.book.format.width;
      await d.key("ArrowLeft");
      await d.key("ArrowLeft");
      await d.key("ArrowLeft", { modifiers: 8 });
      await poll(async () => Math.abs((await mmLeft()) - 7) < 0.01);
      const mm = await mmLeft();
      check("arrows move the picked frame 1 mm, Shift 5 mm", Math.abs(mm - 7) < 0.01, { mm, said: await said() });
      const nudgedTo = (await frameOf(msid, mf.id)).rect;
      // A corner: the frame grows, no smaller than 15 mm; Ctrl+Z takes it back.
      const sel = await d.evaluate(BOX(`.book .spread [data-frame="${mf.id}"] [data-handle="se"]`));
      await d.drag(sel.x, sel.y, sel.x - 400, sel.y - 400);
      const small = await poll(async () => {
        const r = (await frameOf(msid, mf.id))?.rect;
        return r && r.w < nudgedTo.w && r;
      });
      const fw = book.book.format.width;
      const fh = book.book.format.height;
      check("a corner dragged far in leaves the frame 15 mm", small && Math.abs(small.w * fw - 15) < 0.6 && Math.abs(small.h * fh - 15) < 0.6, small && { w: small.w * fw, h: small.h * fh });
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z puts the frame's size back", await poll(async () => Math.abs((await frameOf(msid, mf.id)).rect.w - nudgedTo.w) < 1e-9));

      // A drag cancelled (Esc, or the pointer taken away) sends nothing and puts the frame back.
      const still = await d.evaluate(FRAME(mf.id));
      for (const how of ["Esc", "pointercancel"]) {
        await idle();
        const a0 = await d.evaluate(`window.__acts`);
        await d.move(still.x, still.y);
        await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: still.x, y: still.y, button: "left", clickCount: 1 });
        for (let i = 1; i <= 10; i++) {
          await d.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: still.x - i * 4, y: still.y + i * 2, button: "left", buttons: 1 });
          await d.sleep(16);
        }
        const moving = (await d.evaluate(FRAME(mf.id))).left;
        if (how === "Esc") await d.key("Escape");
        else await d.evaluate(`document.querySelector(".book .stage .spread").dispatchEvent(new PointerEvent("pointercancel", { pointerId: 1, pointerType: "mouse", bubbles: true }))`);
        const back = await when(`Math.abs(${FRAME(mf.id)}.left - ${still.left}) < 1`);
        await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: still.x - 40, y: still.y + 20, button: "left", clickCount: 1 });
        await idle();
        const sent = (await d.evaluate(`window.__acts`)) - a0;
        const r = (await frameOf(msid, mf.id)).rect;
        check(`${how} during a drag cancels it: nothing sent, the frame back`, Math.abs(moving - still.left) > 5 && back && sent === 0 && Math.abs(r.x - nudgedTo.x) < 1e-9, { moving, still: still.left, sent, said: await said() });
      }
      // A change the book refuses: the frame goes back to where the book has it.
      await d.evaluate(`window.__refuse = 1`);
      await d.drag(still.x, still.y, still.x - 50, still.y + 30);
      const putBack = await when(`window.__refuse === 0 && Math.abs(${FRAME(mf.id)}.left - ${still.left}) < 1`);
      await d.evaluate(`window.__refuse = 0`);
      await idle();
      check("a change the book refuses is put back on the page", putBack && Math.abs((await frameOf(msid, mf.id)).rect.x - nudgedTo.x) < 1e-9, { putBack });

      // The keyboard alone: Tab picks a frame of a spread not pinned, an arrow nudges it, and
      // Ctrl+Z at once (before the nudge is sent) undoes it: frame back, spread unpinned.
      book = await lay();
      const ki = book.book.spreads.findIndex((x, i) => i > at && !x.pinned && photosOn(x).length >= 1 && !x.cover);
      await show(ki);
      const ks = book.book.spreads[ki];
      const kfirst = ks.frames.find((f) => f.content.type !== "caption");
      await d.key("Escape");
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("Tab");
      const picked = await when(`(${SEL}) === ${JSON.stringify(kfirst.id)}`);
      check("Tab on the spread picks its first frame, and says so", picked && (await saidLike(/picked/)), { sel: await d.evaluate(SEL), said: await said() });
      await idle();
      const k0 = await d.evaluate(`window.__acts`);
      await d.key("ArrowDown");
      await d.key("z", { modifiers: 2 });
      const undone = await poll(async () => {
        const x = await spreadOf(ks.id);
        const r = x?.frames.find((f) => f.id === kfirst.id)?.rect;
        return x && !x.pinned && r && Math.abs(r.y - kfirst.rect.y) < 1e-9 && (await d.evaluate(`window.__acts - ${k0}`)) === 1;
      });
      check("Ctrl+Z right after an arrow nudge undoes it (the nudge sent first)", undone && (await saidLike(/^Undone/)), { said: await said(), acts: await d.evaluate(`window.__acts - ${k0}`) });

      // Crop mode: a double-click, a drag, Enter keeps it; the spread stays as it was (unpinned).
      book = await lay();
      at = book.book.spreads.findIndex((x, i) => i > ki && !x.pinned && photosOn(x).length >= 1 && !x.cover);
      await show(at);
      const csid = book.book.spreads[at].id;
      const cf = photosOn(book.book.spreads[at])[0];
      const cslot = cf.content.slot;
      const cb = await d.evaluate(FRAME(cf.id));
      const dbl = async () => {
        await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
        await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
        return when(`(${EBAR}).includes("Cropping")`);
      };
      await d.clickAt(cb.x, cb.y);
      await when(`(${SEL}) === ${JSON.stringify(cf.id)}`);
      await dbl();
      check("a double-click opens crop mode, the bar offers Fill, Fit, Centre from C1, Done, Cancel", /Cropping[\s\S]*Fill[\s\S]*Fit[\s\S]*Centre from C1[\s\S]*Done[\s\S]*Cancel/.test(await d.evaluate(EBAR)), await d.evaluate(EBAR));
      check("the photo shows whole, faint, outside the frame", await d.evaluate(`!!document.querySelector('.book .spread [data-frame="${cf.id}"] .ghost')`));
      // A corner scales it up, then a drag moves it.
      const corner = await d.evaluate(BOX(`.book .spread [data-frame="${cf.id}"] [data-corner="se"]`));
      await d.drag(corner.x, corner.y, corner.x + 60, corner.y + 40);
      await d.drag(cb.x, cb.y, cb.x - 30, cb.y - 20);
      await d.key("Enter");
      let ed = await poll(async () => {
        const l = await lay();
        return l.view.doc.crops[cslot] && l;
      });
      const crop = ed?.view.doc.crops[cslot];
      s = (await lay()).book.spreads.find((x) => x.id === csid);
      check("Enter keeps the crop, zoomed in", crop && crop.crop.zoom > 1.05, crop);
      check("a crop pins nothing", s && !s.pinned, { pinned: s?.pinned });
      // Again, Esc: as it was.
      await dbl();
      await d.drag(cb.x, cb.y, cb.x + 40, cb.y);
      await d.key("Escape");
      await saidLike(/Crop left as it was/);
      await idle();
      ed = await lay();
      check("Esc leaves the crop as it was", JSON.stringify(ed.view.doc.crops[cslot]) === JSON.stringify(crop), ed.view.doc.crops[cslot]);
      // Fill from the bar, then a click outside the frame keeps it.
      await dbl();
      await d.click(".book .ebar button", "Fill");
      const empty = await d.evaluate(BOX(".book .stage"));
      await d.clickAt(empty.left + 6, empty.top + 6);
      // Fill may be the crop the frame has by default (centred), which is kept as none.
      const filled = await poll(async () => {
        const c = (await lay()).view.doc.crops[cslot];
        return (!c || Math.abs(c.crop.zoom - 1) < 1e-9) && { c };
      });
      check("a click outside keeps the crop (Fill: zoom 100%)", filled && !(await d.evaluate(EBAR)).includes("Cropping"), filled);

      // An alternate for this book: `]` on the stacked slot's frame.
      ed = await lay();
      const si = ed.book.spreads.findIndex((x) => x.frames.some((f) => f.content.type === "slot" && f.content.slot === setup.stacked));
      await show(si);
      const sf = ed.book.spreads[si].frames.find((f) => f.content.type === "slot" && f.content.slot === setup.stacked);
      const sb = await d.evaluate(FRAME(sf.id));
      check("a frame with alternates shows its counter", (await d.evaluate(`document.querySelector('.book .spread [data-frame="${sf.id}"] .count')?.innerText`)) === "1/2");
      await d.clickAt(sb.x, sb.y);
      await when(`(${SEL}) === ${JSON.stringify(sf.id)}`);
      await d.key("]");
      const chose = await poll(async () => (await lay()).view.doc.chosen[setup.stacked] === setup.alt);
      check("] shows the slot's next alternate in this book only", chose, { chosen: (await lay()).view.doc.chosen, said: await said() });
      const version = await inv("project_doc", { version: setup.version });
      const vslot = version.doc.sequence.sections[0].slots.find((x) => x.id === setup.stacked);
      check("the version's own choice stays", vslot.kind.chosen !== setup.alt);
      await d.key("[");
      check("[ goes back, and the book follows the version again", await poll(async () => !(setup.stacked in (await lay()).view.doc.chosen)));

      // A caption typed in place: the bar says it is the book's own.
      ed = await lay();
      const cap = ed.book.spreads[si].frames.find((f) => f.content.type === "caption");
      const cslotOf = cap.content.slot;
      const WORDS = `document.querySelector('.book .spread [data-frame="${cap.id}"] .words')`;
      const cw = await d.evaluate(BOX(`.book .spread [data-frame="${cap.id}"] .words`));
      const typeIn = async (text) => {
        await d.clickAt(cw.x, cw.y);
        await when(`document.activeElement === ${WORDS}`);
        await d.key("a", { modifiers: 2 });
        await d.type(text, 10);
      };
      const captionNow = async () => (await lay()).view.doc.captions[cslotOf];
      await typeIn("Harbour at dawn");
      await d.key("Enter");
      check("a caption typed in place is the book's own", await poll(async () => (await captionNow()) === "Harbour at dawn"), (await lay()).view.doc.captions);
      await d.clickAt(cw.x, cw.y);
      check("the bar says the caption is changed in this book", await when(`(${EBAR}).includes("changed in this book")`), await d.evaluate(EBAR));
      // Save to C1 at once, the field not left: the words typed are the ones queued.
      await d.key("a", { modifiers: 2 });
      await d.type("Harbour at dusk", 10);
      await d.click(".book .ebar button", "Save to C1");
      const sent = await poll(async () => {
        const all = await inv("pending");
        const mine = all.filter((p) => JSON.stringify(p).includes("Harbour at d"));
        return mine.length && mine;
      });
      if (sent) queued.push(...sent.map((p) => p.key));
      check("Save to C1 right after typing queues the words typed", sent && JSON.stringify(sent).includes("Harbour at dusk") && !JSON.stringify(sent).includes("Harbour at dawn"), sent && sent.map((p) => JSON.stringify(p).match(/Harbour at \w+/g)));
      if (queued.length) await inv("discard", { keys: queued.splice(0) });
      // Restore from C1 at once, half-typed words in the field: the book follows C1 again.
      await typeIn("Half typed");
      await when(`(${EBAR}).includes("Restore from C1")`);
      await d.click(".book .ebar button", "Restore from C1");
      const restored = await poll(async () => !(cslotOf in (await lay()).view.doc.captions) && (await d.evaluate(`${WORDS}?.innerText ?? ""`)) !== "Half typed");
      check("Restore from C1 right after typing takes the book's caption away", restored, { captions: (await lay()).view.doc.captions, said: await said(), words: await d.evaluate(`${WORDS}?.innerText`) });
      // The caption moved by its grip pins the spread.
      await idle();
      const grip = await d.evaluate(BOX(`.book .spread [data-grip="${cap.id}"]`));
      await d.drag(grip.x, grip.y, grip.x + 30, grip.y + 30);
      const capMoved = await poll(async () => {
        const x = (await lay()).book.spreads[si];
        const c = x.frames.find((f) => f.id === cap.id);
        return x.pinned && Math.abs(c.rect.y - cap.rect.y) > 0.01 && c;
      });
      check("a caption dragged by its grip moves, and pins its spread", capMoved, { from: cap.rect, to: capMoved?.rect });

      // The format: 30×30 by its preset; pinned spreads are to review, one is marked reviewed.
      await d.click(".book .top button", "Book setup");
      await d.click(".book .settings button", "Format…");
      await d.waitFor(".book .format", null);
      await d.click(".book .format .presets button", "30×30");
      await d.click(".book .format button", "Apply");
      ed = await poll(async () => {
        const l = await lay();
        return l.book.format.width === 300 && l;
      });
      const pinned = (ed || (await lay())).book.spreads.filter((x) => x.pinned);
      check("a preset sets the format", !!ed, (await lay()).book.format);
      check("pinned spreads are to review after a format change", pinned.length >= 2 && pinned.every((x) => x.review.includes("marked")), pinned.map((x) => x.review));
      check("the strip marks them to review", await when(`document.querySelectorAll(".book .strip .badge.review").length >= 1`));
      book = await lay();
      const ri = book.book.spreads.findIndex((x) => x.id === sid);
      await show(ri);
      await d.click(".book .ebar button", "Mark reviewed");
      check("Mark reviewed takes the mark off", await poll(async () => (await spreadOf(sid)).review.length === 0));
      // Undo and redo: the mark back, the format back, and forward again.
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("Escape");
      await d.key("z", { modifiers: 2 });
      await poll(async () => (await spreadOf(sid)).review.includes("marked"));
      await d.key("z", { modifiers: 2 });
      const back = await poll(async () => (await lay()).book.format.width === 240);
      check("Ctrl+Z twice: the review mark and then the format are back as they were", back && (await spreadOf(sid)).review.length === 0, (await lay()).book.format);
      await d.key("y", { modifiers: 2 });
      check("Ctrl+Y: the format again", await poll(async () => (await lay()).book.format.width === 300));
      await d.click(".projects .bar .undo button[aria-label=Undo]");
      check("the bar's ↶ undoes in the book too", await poll(async () => (await lay()).book.format.width === 240));

      // Reset to template: the spread follows the sequence again.
      book = await lay();
      await show(book.book.spreads.findIndex((x) => x.id === sid));
      await d.click(".book .ebar button", "Reset to template");
      s = await poll(async () => {
        const x = await spreadOf(sid);
        return (!x || !x.pinned) && { pinned: x?.pinned ?? null };
      });
      check("Reset to template unpins the spread", s, { ...s, said: await said() });

      // Chapter start: "Harbour"'s title page taken out from its frame's bar, put back from
      // the book bar's "changes vs story" chip; Delete on it, and Ctrl+Z; then no chapter
      // pages at all (Continue), and back.
      const harbour = (await inv("project_doc", { version: setup.version })).doc.sequence.sections[1].id;
      const titleOf = (x) => x.frames.find((f) => f.content.type === "section" && f.content.section === harbour);
      const titled = async () => (await lay()).book.spreads.some((x) => titleOf(x));
      const pickTitle = async () => {
        book = await lay();
        const k = book.book.spreads.findIndex((x) => titleOf(x));
        await show(k);
        const t = await d.evaluate(FRAME(titleOf(book.book.spreads[k]).id));
        await d.clickAt(t.x, t.y);
        return when(`(${EBAR}).includes("Chapter page")`);
      };
      check("a chapter's title page picked: the bar says Chapter page", await pickTitle(), { bar: await d.evaluate(EBAR) });
      await d.click(".book .ebar button", "Remove chapter page");
      check("Remove chapter page takes it out of the book", await poll(async () => !(await titled())), { said: await said() });
      check("the said line tells which", await saidLike(/Chapter page of “Harbour” removed/), { said: await said() });
      check("the book bar counts it", await when(`(document.querySelector(".book .top .chip.removed")?.innerText ?? "").includes("1 change vs story")`));
      await d.click(".book .top .chip.removed");
      await d.waitFor(".menu button", "Follow story");
      await d.click(".menu button", "Follow story");
      check("Restore puts it back", await poll(titled), { said: await said() });
      check("and the chip goes", await when(`!document.querySelector(".book .top .chip.removed")`));
      await pickTitle();
      await d.key("Delete");
      check("Delete on it takes it out too", await poll(async () => !(await titled())), { said: await said() });
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z puts it back", await poll(titled));
      await d.click(".book .top button", "Book setup");
      await d.waitFor(".book .settings .seg button", "Continue");
      await d.click(".book .settings .seg button", "Continue");
      check("Chapter start: Continue leaves no title page", await poll(async () => (await lay()).book.spreads.every((x) => !x.frames.some((f) => f.content.type === "section"))));
      await d.click(".book .settings .seg button", "Title spread");
      check("Title spread brings them back", await poll(titled));

      // Default layout: Varied gives the photo pages Whole photo, Window or Full, by their shapes.
      await d.click(".book .settings .seg button", "Varied");
      const varied = await poll(async () => {
        const l = await lay();
        return l.book.default_layout === "varied_by_shape" && l;
      });
      const used = new Set((varied?.book.spreads ?? []).flatMap((x) => [0, 1].flatMap((k) => (x.sides[k].key != null && !x.sides[k].own ? [x.template[k]] : []))));
      check("Default layout: Varied lays the photo pages out by their shapes", varied && used.has("whole") && [...used].every((t) => ["whole", "window", "full"].includes(t)), { used: [...used], said: await said() });
      check("the said line tells the default layout", await saidLike(/^Default layout: Varied/), await said());
      await d.click(".book .settings .seg button", "Margin");
      check("Default layout: Margin again", await poll(async () => (await lay()).book.default_layout === "margin"));
      await d.click(".book .settings .buttons button", "Done");

      // Several pages at once: the left page shown, Ctrl+click the right one, Shift+click on
      // to a page two spreads on; "Window" gives them all theirs in one change, Ctrl+Z takes
      // it all back; Book default; Esc lets go.
      const windows = async () => (await lay()).changes.filter((c) => c.type === "page_layout" && c.template === "window").length;
      book = await lay();
      const free = (i) => i >= 0 && i < book.book.spreads.length && !book.book.spreads[i].pinned && !book.book.spreads[i].cover && book.book.spreads[i].template[0] !== "spread" && book.book.spreads[i].sides.every((p) => p.key != null && p.slots.length === 1);
      const first = book.book.spreads.findIndex((x, i) => free(i) && free(i + 1) && free(i + 2));
      await show(first);
      await d.click(".book .templates .seg button", "left");
      const page = async (side) => {
        const r = await d.evaluate(BOX(".book .stage .spread"));
        return [r.left + r.w * (side ? 0.75 : 0.25), r.top + r.h * 0.5];
      };
      await d.clickAt(...(await page(1)), { modifiers: 2 });
      check("Ctrl+click picks a page, with the page shown: the bar says Layout · 2 pages", await when(`(${BAR}).includes("Layout · 2 pages")`), await d.evaluate(BAR));
      await show(first + 2);
      await d.clickAt(...(await page(1)), { modifiers: 8 });
      check("Shift+click picks the pages on to it, across spreads", await when(`(${BAR}).includes("Layout · 6 pages")`), await d.evaluate(BAR));
      check("the strip marks the spreads with pages picked", await when(`document.querySelectorAll(".book .strip .badge.picked").length === 3`));
      const rev0 = (await lay()).view.rev;
      await d.click(".book .templates .tp", "Window");
      check("one layout for all the pages picked", await poll(async () => (await windows()) === 6), { windows: await windows(), said: await said() });
      check("in one change", (await lay()).view.rev === rev0 + 1, { rev0, rev: (await lay()).view.rev });
      check("the said line tells how many pages", await saidLike(/^Layout “Window” on 6 pages/), await said());
      check("the pick stays on the same pages", await when(`(${BAR}).includes("Layout · 6 pages")`), await d.evaluate(BAR));
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z takes back all six at once", await poll(async () => (await windows()) === 0), { windows: await windows() });
      await d.key("y", { modifiers: 2 });
      await poll(async () => (await windows()) === 6);
      await d.click(".book .templates button", "Book default");
      check("Book default gives every page picked the default again", await poll(async () => (await windows()) === 0), { windows: await windows(), said: await said() });
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("Escape");
      check("Esc lets go of the pick", await when(`!(${BAR}).includes("pages") && !document.querySelector(".book .strip .badge.picked")`), await d.evaluate(BAR));

      // The page menu from the keyboard (Shift+F10): pick a chapter's photo pages; Layout ▸.
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("F10", { modifiers: 8 });
      await d.waitFor(".menu button", "Pick all photo pages of this chapter");
      await d.click(".menu button", "Pick all photo pages of this chapter");
      book = await lay();
      const doc = (await inv("project_doc", { version: setup.version })).doc;
      const shownSpread = book.book.spreads[first + 2];
      const chapterOf = new Map(doc.sequence.sections.flatMap((x) => x.slots.map((sl) => [sl.id, x.id])));
      const ch = chapterOf.get(shownSpread.sides[0].slots[0]);
      const inChapter = book.book.spreads.flatMap((x) => (x.template[0] === "spread" ? [x.sides[0]] : x.sides)).filter((p) => p.key != null && chapterOf.get(p.slots[0] ?? p.lead) === ch).length;
      check("Pick all photo pages of this chapter", await when(`(${BAR}).includes("Layout · ${inChapter} pages")`), { bar: await d.evaluate(BAR), inChapter });
      await d.key("Escape");
      await when(`!(${BAR}).includes("pages")`);
      const target = shownSpread.sides[0].key;
      await d.click(".book .templates .seg button", "left");
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("F10", { modifiers: 8 });
      await d.waitFor(".menu button", "Layout");
      await d.click(".menu button", "Layout");
      await d.waitFor(".menu button", "4 grid");
      await d.click(".menu button", "4 grid");
      const four = await poll(async () => (await lay()).changes.some((c) => c.type === "page_layout" && c.page === target && c.template === "four"));
      check("Layout ▸ 4 grid in the page menu: the page's own, pulling the next photos in", four && (await saidLike(new RegExp(`^Layout “4 grid” on p\\.${target}; \\d+ photos? pulled in`))), await said());
      // A blank page put before it: p.N is no photo page now, and its own layout goes, said.
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await d.key("F10", { modifiers: 8 });
      await d.waitFor(".menu button", "Insert blank page before");
      await d.click(".menu button", "Insert blank page before");
      const gone = await poll(async () => !(await lay()).changes.some((c) => c.type === "page_layout"));
      check("a page's own layout is dropped when its page holds no photo page, and the said line tells", gone && (await saidLike(new RegExp(`own layout of p\\.${target} was dropped`))), await said());
      await d.key("z", { modifiers: 2 });
      check("Ctrl+Z brings the page's own layout back with the page gone", await poll(async () => (await lay()).changes.some((c) => c.type === "page_layout" && c.page === target)));
      await d.key("z", { modifiers: 2 });
      check("and Ctrl+Z again: the book default", await poll(async () => !(await lay()).changes.some((c) => c.type === "page_layout")));

      // Renaming the book keeps the spread shown (it is not opened again from the start).
      book = await lay();
      await show(Math.min(5, book.book.spreads.length - 1));
      const shown = await d.evaluate(CUR);
      await d.rightClick(".projects .edition-tabs .tab", "Check book");
      await d.waitFor(".menu button", "Rename");
      await d.click(".menu button", "Rename");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Check book renamed", 10);
      await d.key("Enter");
      const renamed = await poll(async () => (await inv("project_editions", { id: setup.id }))[0]?.meta.name === "Check book renamed");
      await when(`(${EBAR}).includes("Spread")`);
      check("a book renamed keeps the spread shown", renamed && (await d.evaluate(CUR)) === shown, { shown, now: await d.evaluate(CUR) });

      // Keyboard and screen readers: icon buttons named, the live line.
      const unnamed = await d.evaluate(`[...document.querySelectorAll(".book button")].filter((b) => !(b.innerText.trim() || b.getAttribute("aria-label"))).length`);
      check("every button of the book has a name", unnamed === 0, { unnamed });
      check("the said line is a live region", await d.evaluate(`document.querySelector(".projects .said")?.getAttribute("aria-live") === "polite"`));

      // 1000 slots: a book of them opened from the Story tab.
      const big = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 1000 } })).rows;
        const p = await inv("project_create", { name: "Check book 1000" });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }], label: "1000", coalesce: null });
        const e = await inv("project_edition_create", { id: p.id, name: "Big book", version: null });
        const t0 = performance.now();
        const l = await inv("project_edition_layout", { edition: e.edition });
        const layoutMs = performance.now() - t0;
        localStorage.setItem("project", p.id);
        localStorage.setItem("project-tab:" + p.id, "story");
        return { id: p.id, slots, spreads: l.book.spreads.length, last: l.book.spreads.at(-1).id, layoutMs: Math.round(layoutMs) };
      })()`);
      made.push(big.id);
      const timer = (name, type, until) =>
        d.evaluate(`(() => {
          window[${JSON.stringify(name)}] = null;
          addEventListener(${JSON.stringify(type)}, () => {
            const t0 = performance.now();
            const wait = () => (${until})
              ? requestAnimationFrame(() => requestAnimationFrame(() => (window[${JSON.stringify(name)}] = performance.now() - t0)))
              : requestAnimationFrame(wait);
            wait();
          }, { capture: true, once: true });
        })()`);
      /** The time measured, or the time-out said as such (not a number that looks like one). */
      const timed = async (name) => {
        try {
          await d.waitFor(null, null, { fn: `window.${name} !== null`, timeout: 15000 });
        } catch (e) {
          return { ms: null, error: String(e?.message ?? e) };
        }
        return { ms: Math.round(await d.evaluate(`window.${name}`)) };
      };
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .board [data-slot]", null, { timeout: 15000 });
      await when(`[...document.querySelectorAll(".projects .board img")].every((i) => i.complete) && window.__inflight === 0`, 15000);
      const UNTIL = `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0 && document.querySelectorAll(".book .strip .mini").length > 3 && [...document.querySelectorAll(".book .stage .spread img")].every((i) => i.complete)`;
      // The tabs come with the books' read (a 1000-slot story laid out to count its changes).
      const t0 = Date.now();
      await d.waitFor(".projects .edition-tabs .tab", "Big book", { timeout: 15000 });
      const tabsMs = Date.now() - t0;
      await timer("__book", "click", UNTIL);
      await d.click(".projects .edition-tabs .tab", "Big book");
      const opened = await timed("__book");
      // The strip of ~550 spreads scrolled to its end: still only a few drawn.
      await d.evaluate(`(() => { const s = document.querySelector(".book .strip"); s.scrollLeft = s.scrollWidth; s.dispatchEvent(new Event("scroll")); })()`);
      await when(`!!document.querySelector('.book .strip .mini[data-spread=${JSON.stringify(big.last)}]')`);
      const drawn = await d.evaluate(`document.querySelectorAll(".book .strip .mini").length`);
      await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
      await timer("__step", "keydown", `document.querySelector(".book .strip .mini.on")?.dataset.spread === ${JSON.stringify(big.last)} && document.querySelectorAll(".book .stage .spread [data-frame]").length > 0`);
      await d.key("End");
      const stepped = await timed("__step");
      console.log(JSON.stringify({ timings: { slots: big.slots.length, spreads: big.spreads, layoutCallMs: big.layoutMs, tabsAfterBoardMs: tabsMs, openSpreadsMs: opened.ms, endKeyMs: stepped.ms, stripDrawn: drawn, budgetMs: BUDGET_MS } }));
      // A wall-clock time on whatever machine runs this: the number is reported against the
      // budget, and only a time-out or three times the budget fails.
      check(`1000 slots: the book's tab opens from the Story tab (budget ${BUDGET_MS} ms, fails past 3×)`, opened.ms !== null && opened.ms < 3 * BUDGET_MS, { ...opened, withinBudget: opened.ms !== null && opened.ms < BUDGET_MS });
      check("1000 slots: End reaches the last spread", stepped.ms !== null, stepped);
      check("1000 slots: the strip draws only the spreads near the screen", drawn > 0 && drawn < 40, { drawn });
    } finally {
      await d.evaluate(UNPATCH).catch(() => {});
      if (queued.length) await d.invoke("discard", { keys: queued }).catch(() => {});
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(`${ROOM}; ${keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`}`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
