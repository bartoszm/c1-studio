// P4b of Projects: the book's spreads editor. Makes a project of 40 photos in two chapters
// (one slot a stack of two), opens the Spreads view and makes a book there, steps through
// the spreads by keys and by the strip, applies a template (the spread pins), moves a frame
// by a drag and by the arrows (pinned, the said line tells), resizes one by a corner, swaps two
// photos by Alt+drag and by Alt+→, crops in crop mode (Enter keeps it, Esc leaves it, a click
// outside keeps it, and none pins), shows another alternate with `]`, types a caption (the bar
// says whose it is, Restore from C1 takes it back), moves a caption by its grip, changes the
// format by a preset (pinned spreads to review, one marked reviewed), undoes and redoes, resets
// a spread to its template, and times opening a book of a 1000-slot version. Real mouse and key
// input on the page; the projects are made through the app's own calls. Only the test
// instance's library is written; the projects made are deleted at the end.
// Expected: every step ok, the timings, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/book.mjs --port 9239
const SAID = `document.querySelector(".projects .said")?.innerText ?? ""`;
const EBAR = `document.querySelector(".book .ebar")?.innerText ?? ""`;
const CUR = `document.querySelector(".book .strip .mini.on")?.dataset.spread ?? null`;
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;
const FRAME = (id) => BOX(`.book .spread [data-frame="${id}"]`);

export default {
  name: "check-book",
  title: "The book's spreads",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    await d.settle();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok });
      console.log(JSON.stringify({ step, ok, got }));
    };
    const inv = (cmd, args) => d.invoke(cmd, args);
    const made = [];
    const ROOM = `["project-pairs", "side-off", "project-strip-off", "project-pool-off", "project-view", "book-guides-off"].forEach((k) => localStorage.removeItem(k))`;
    await d.evaluate(ROOM);
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);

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
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .tabs button", "Spreads");
    await d.click(".projects .bar .tabs button", "Spreads");
    await d.waitFor(".book .intro button", "New book");
    await d.click(".book .intro button", "New book");
    await d.waitFor(".confirm", null);
    await d.key("a", { modifiers: 2 });
    await d.type("Check book", 10);
    await d.key("Enter");
    await d.waitFor(".book .stage .spread [data-frame]", null);
    await d.sleep(800);
    const editions = await inv("project_editions", { id: setup.id });
    const edition = editions[0]?.id;
    check("a book is made in the Spreads view, laying out the version open", editions.length === 1 && editions[0].version === setup.version, editions);
    const lay = () => inv("project_edition_layout", { edition });
    const spreadOf = async (id) => (await lay()).book.spreads.find((s) => s.id === id);
    const said = () => d.evaluate(SAID);
    const settle = async () => {
      // Each change is sent and read back; the page follows within a moment.
      await d.sleep(700);
    };
    let book = await lay();
    check("the strip shows the book's spreads", (await d.evaluate(`document.querySelectorAll(".book .strip .mini").length`)) > 3 && book.book.spreads.length > 5, { spreads: book.book.spreads.length });

    // Stepping through the spreads: → on the stage, and a click on the strip.
    const stage = await d.evaluate(BOX(".book .stage .spread"));
    await d.clickAt(stage.x, stage.bottom - 4);
    const was = await d.evaluate(CUR);
    await d.key("ArrowRight");
    await d.sleep(300);
    const next = await d.evaluate(CUR);
    check("→ goes to the next spread", was === book.book.spreads[0].id && next === book.book.spreads[1].id, { was, next });
    await d.key("ArrowLeft");
    await d.sleep(200);
    check("← goes back", (await d.evaluate(CUR)) === book.book.spreads[0].id);
    /** Shows spread `i` by its tile in the strip. */
    const show = async (i) => {
      await d.evaluate(`(() => { const s = document.querySelector(".book .strip"); s.scrollLeft = ${i} * 142 - 200; s.dispatchEvent(new Event("scroll")); })()`);
      await d.sleep(200);
      await d.click(`.book .strip .mini[data-spread="${book.book.spreads[i].id}"]`);
      await d.sleep(400);
    };
    // A spread of photos laid out from the sequence: the first with two photo frames or more.
    const photosOn = (s) => s.frames.filter((f) => f.content.type === "slot" && f.key);
    let at = book.book.spreads.findIndex((s) => !s.pinned && photosOn(s).length === 1 && !s.cover && s.template[0] !== "spread");
    await show(at);
    check("a click on the strip shows that spread", (await d.evaluate(CUR)) === book.book.spreads[at].id, { at });

    // A template: "2 tall" on the right page pins the spread.
    const sid = book.book.spreads[at].id;
    await d.click(".book .templates .seg button", "right");
    await d.click(".book .templates .tp", "2 tall");
    await settle();
    let s = await spreadOf(sid);
    check("a template on the right page pins the spread", s?.pinned && s.template[1] === "two_tall", { template: s?.template, pinned: s?.pinned, said: await said() });
    check("the strip shows the pin", await d.evaluate(`!!document.querySelector('.book .strip .mini[data-spread="${sid}"] .badge.pin')`));
    check("the bar offers Reset to template", (await d.evaluate(EBAR)).includes("Reset to template"));

    // Swap: Alt+drag one photo onto the other.
    let [a, b] = photosOn(s).filter((f) => f.rect.x >= 1);
    let ka = a?.key;
    let kb = b?.key;
    const fa = await d.evaluate(FRAME(a.id));
    const fb = await d.evaluate(FRAME(b.id));
    await d.drag(fa.x, fa.y, fb.x, fb.y, { modifiers: 1 });
    await settle();
    s = await spreadOf(sid);
    check("Alt+drag onto another frame swaps the photos", s.frames.find((f) => f.id === a.id)?.key === kb && s.frames.find((f) => f.id === b.id)?.key === ka, { said: await said() });
    check("the said line tells of the swap", (await said()).startsWith("Swapped the photos"), await said());
    // And back by the keys: the frame picked, Alt+→ swaps it with the next photo.
    await d.clickAt(fb.x, fb.y);
    await d.key("ArrowLeft", { modifiers: 1 });
    await settle();
    s = await spreadOf(sid);
    check("Alt+← swaps a picked frame with the photo before it", s.frames.find((f) => f.id === a.id)?.key === ka, {});

    // Move: a frame of an unpinned spread dragged pins it; the pink guides show while snapped.
    book = await lay();
    at = book.book.spreads.findIndex((x, i) => i > at && !x.pinned && photosOn(x).length >= 1 && !x.cover);
    await show(at);
    const msid = book.book.spreads[at].id;
    const mf = photosOn(book.book.spreads[at])[0];
    const box = await d.evaluate(FRAME(mf.id));
    await d.move(box.x, box.y);
    await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
    // Every call to the backend counted while the frame is dragged: there should be none.
    await d.evaluate(`(() => { const i = window.__TAURI_INTERNALS__; window.__calls = 0; window.__invoke ??= i.invoke; i.invoke = (...a) => { window.__calls++; return window.__invoke(...a); }; })()`);
    for (let i = 1; i <= 20; i++) {
      await d.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: box.x + i * 2, y: box.y + i, button: "left", buttons: 1 });
      await d.sleep(16);
    }
    const midDrag = await d.evaluate(`({ calls: window.__calls, live: document.querySelector('.book .spread [data-frame="${mf.id}"]').getBoundingClientRect().x })`);
    await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x + 40, y: box.y + 20, button: "left", clickCount: 1 });
    await settle();
    s = await spreadOf(msid);
    const movedTo = s.frames.find((f) => f.id === mf.id)?.rect;
    await d.evaluate(`window.__TAURI_INTERNALS__.invoke = window.__invoke`);
    check("the frame follows the pointer while dragged, with no call to the backend", Math.abs(midDrag.live - box.left) > 5 && midDrag.calls === 0, { midDrag, from: box.left });
    check("a frame moved by a drag pins its spread", s.pinned && movedTo && Math.abs(movedTo.x - mf.rect.x) > 0.005, { from: mf.rect, to: movedTo });
    check("the said line tells the frame moved and the spread is pinned", /Moved the frame.*pinned/.test(await said()), await said());
    // The arrows: 7 mm left (the drag may have taken it to the right edge), sent once.
    const before = movedTo;
    await d.key("ArrowLeft");
    await d.key("ArrowLeft");
    await d.key("ArrowLeft", { modifiers: 8 });
    await d.sleep(1200);
    s = await spreadOf(msid);
    const nudgedTo = s.frames.find((f) => f.id === mf.id)?.rect;
    const mm = (before.x - nudgedTo.x) * book.book.format.width;
    check("arrows move the picked frame 1 mm, Shift 5 mm", Math.abs(mm - 7) < 0.01, { mm, said: await said(), focus: await d.evaluate(`document.activeElement?.className`), sel: await d.evaluate(`document.querySelector(".book .spread .sel")?.dataset.frame ?? null`), mf: mf.id });
    // A corner: the frame grows, no smaller than 15 mm.
    const sel = await d.evaluate(BOX(`.book .spread [data-frame="${mf.id}"] [data-handle="se"]`));
    await d.drag(sel.x, sel.y, sel.x - 400, sel.y - 400);
    await settle();
    s = await spreadOf(msid);
    const small = s.frames.find((f) => f.id === mf.id)?.rect;
    check("a corner dragged far in leaves the frame 15 mm", Math.abs(small.w * book.book.format.width - 15) < 0.6 && Math.abs(small.h * book.book.format.height - 15) < 0.6, { w: small.w * book.book.format.width, h: small.h * book.book.format.height });
    await d.key("z", { modifiers: 2 });
    await settle();

    // Crop mode: a double-click, a drag, Enter keeps it; the spread stays as it was (unpinned).
    book = await lay();
    at = book.book.spreads.findIndex((x, i) => i > at && !x.pinned && photosOn(x).length >= 1 && !x.cover);
    await show(at);
    const csid = book.book.spreads[at].id;
    const cf = photosOn(book.book.spreads[at])[0];
    const cslot = cf.content.slot;
    let cb = await d.evaluate(FRAME(cf.id));
    await d.clickAt(cb.x, cb.y);
    await d.sleep(100);
    await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
    await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
    await d.sleep(400);
    check("a double-click opens crop mode, the bar offers Fill, Fit, Centre from C1, Done, Cancel", /Cropping[\s\S]*Fill[\s\S]*Fit[\s\S]*Centre from C1[\s\S]*Done[\s\S]*Cancel/.test(await d.evaluate(EBAR)), await d.evaluate(EBAR));
    check("the photo shows whole, faint, outside the frame", await d.evaluate(`!!document.querySelector('.book .spread [data-frame="${cf.id}"] .ghost')`));
    // A corner scales it up, then a drag moves it.
    const corner = await d.evaluate(BOX(`.book .spread [data-frame="${cf.id}"] [data-corner="se"]`));
    await d.drag(corner.x, corner.y, corner.x + 60, corner.y + 40);
    await d.drag(cb.x, cb.y, cb.x - 30, cb.y - 20);
    await d.key("Enter");
    await settle();
    let ed = await lay();
    const crop = ed.view.doc.crops[cslot];
    s = ed.book.spreads.find((x) => x.id === csid);
    check("Enter keeps the crop, zoomed in", crop && crop.crop.zoom > 1.05, crop);
    check("a crop pins nothing", s && !s.pinned, { pinned: s?.pinned });
    // Again, Esc: as it was.
    await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
    await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
    await d.sleep(300);
    await d.drag(cb.x, cb.y, cb.x + 40, cb.y);
    await d.key("Escape");
    await settle();
    ed = await lay();
    check("Esc leaves the crop as it was", JSON.stringify(ed.view.doc.crops[cslot]) === JSON.stringify(crop), ed.view.doc.crops[cslot]);
    // Fill from the bar, then a click outside the frame keeps it.
    await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
    await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: cb.x, y: cb.y, button: "left", clickCount: 2 });
    await d.sleep(300);
    await d.click(".book .ebar button", "Fill");
    const empty = await d.evaluate(BOX(".book .stage"));
    await d.clickAt(empty.left + 6, empty.top + 6);
    await settle();
    ed = await lay();
    // Fill may be the crop the frame has by default (centred), which is kept as none.
    const filled = ed.view.doc.crops[cslot];
    check("a click outside keeps the crop (Fill: zoom 100%)", !filled || Math.abs(filled.crop.zoom - 1) < 1e-9, filled);

    // An alternate for this book: `]` on the stacked slot's frame.
    ed = await lay();
    const si = ed.book.spreads.findIndex((x) => x.frames.some((f) => f.content.type === "slot" && f.content.slot === setup.stacked));
    await show(si);
    const sf = ed.book.spreads[si].frames.find((f) => f.content.type === "slot" && f.content.slot === setup.stacked);
    const sb = await d.evaluate(FRAME(sf.id));
    check("a frame with alternates shows its counter", (await d.evaluate(`document.querySelector('.book .spread [data-frame="${sf.id}"] .count')?.innerText`)) === "1/2");
    await d.clickAt(sb.x, sb.y);
    await d.key("]");
    await settle();
    ed = await lay();
    check("] shows the slot's next alternate in this book only", ed.view.doc.chosen[setup.stacked] === setup.alt, { chosen: ed.view.doc.chosen, said: await said() });
    const version = await inv("project_doc", { version: setup.version });
    const vslot = version.doc.sequence.sections[0].slots.find((x) => x.id === setup.stacked);
    check("the version's own choice stays", vslot.kind.chosen !== setup.alt);
    await d.key("[");
    await settle();
    check("[ goes back, and the book follows the version again", !(setup.stacked in (await lay()).view.doc.chosen));

    // A caption typed in place: the bar says it is the book's own; Restore from C1 takes it back.
    ed = await lay();
    const cap = ed.book.spreads[si].frames.find((f) => f.content.type === "caption");
    const cw = await d.evaluate(BOX(`.book .spread [data-frame="${cap.id}"] .words`));
    await d.clickAt(cw.x, cw.y);
    await d.sleep(200);
    await d.key("a", { modifiers: 2 });
    await d.type("Harbour at dawn", 10);
    await d.key("Enter");
    await settle();
    ed = await lay();
    check("a caption typed in place is the book's own", ed.view.doc.captions[cap.content.slot] === "Harbour at dawn", ed.view.doc.captions);
    await d.clickAt(cw.x, cw.y);
    await d.sleep(300);
    check("the bar says the caption is changed in this book", (await d.evaluate(EBAR)).includes("changed in this book"), await d.evaluate(EBAR));
    await d.click(".book .ebar button", "Restore from C1");
    await settle();
    ed = await lay();
    check("Restore from C1 takes the book's caption away", !(cap.content.slot in ed.view.doc.captions), { captions: ed.view.doc.captions, said: await said(), bar: await d.evaluate(EBAR), words: await d.evaluate(`document.querySelector('.book .spread [data-frame="${cap.id}"] .words')?.innerText`) });
    // The caption moved by its grip pins the spread.
    const grip = await d.evaluate(BOX(`.book .spread [data-grip="${cap.id}"]`));
    await d.drag(grip.x, grip.y, grip.x + 30, grip.y + 30);
    await settle();
    ed = await lay();
    const capNow = ed.book.spreads[si].frames.find((f) => f.id === cap.id);
    check("a caption dragged by its grip moves, and pins its spread", ed.book.spreads[si].pinned && Math.abs(capNow.rect.y - cap.rect.y) > 0.01, { from: cap.rect, to: capNow.rect });

    // The format: 30×30 by its preset; pinned spreads are to review, one is marked reviewed.
    await d.click(".book .top button", "Format…");
    await d.waitFor(".book .format", null);
    await d.click(".book .format .presets button", "30×30");
    await d.click(".book .format button", "Apply");
    await settle();
    ed = await lay();
    const pinned = ed.book.spreads.filter((x) => x.pinned);
    check("a preset sets the format", ed.book.format.width === 300 && ed.book.format.height === 300, ed.book.format);
    check("pinned spreads are to review after a format change", pinned.length >= 2 && pinned.every((x) => x.review.includes("marked")), pinned.map((x) => x.review));
    check("the strip marks them to review", (await d.evaluate(`document.querySelectorAll(".book .strip .badge.review").length`)) >= 1);
    const ri = ed.book.spreads.findIndex((x) => x.id === sid);
    await show(ri);
    await d.click(".book .ebar button", "Mark reviewed");
    await settle();
    check("Mark reviewed takes the mark off", (await spreadOf(sid)).review.length === 0);
    // Undo and redo: the mark back, the format back, and forward again.
    await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
    await d.key("Escape");
    await d.key("z", { modifiers: 2 });
    await settle();
    await d.key("z", { modifiers: 2 });
    await settle();
    ed = await lay();
    check("Ctrl+Z twice: the review mark and then the format are back as they were", ed.book.format.width === 240 && (await spreadOf(sid)).review.length === 0, ed.book.format);
    await d.key("y", { modifiers: 2 });
    await settle();
    check("Ctrl+Y: the format again", (await lay()).book.format.width === 300);
    await d.click(".projects .bar .undo button[aria-label=Undo]");
    await settle();
    check("the bar's ↶ undoes in the book too", (await lay()).book.format.width === 240);

    // Reset to template: the spread follows the sequence again.
    await show(ri);
    await d.click(".book .ebar button", "Reset to template");
    await settle();
    s = await spreadOf(sid);
    check("Reset to template unpins the spread", !s || !s.pinned, { pinned: s?.pinned, said: await said() });

    // Keyboard and screen readers: icon buttons named, the live line.
    const unnamed = await d.evaluate(`[...document.querySelectorAll(".book button")].filter((b) => !(b.innerText.trim() || b.getAttribute("aria-label"))).length`);
    check("every button of the book has a name", unnamed === 0, { unnamed });
    check("the said line is a live region", await d.evaluate(`document.querySelector(".projects .said")?.getAttribute("aria-live") === "polite"`));

    // 1000 slots: a book of them opened from the sequence view.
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
      localStorage.setItem("book:" + p.id, e.edition);
      localStorage.setItem("project-view", "sequence");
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
    const timed = async (name) => {
      await d.waitFor(null, null, { fn: `window.${name} !== null`, timeout: 15000 }).catch(() => {});
      return d.evaluate(`Math.round(window.${name} ?? -1)`);
    };
    await d.click("nav.tabs button", "Photos");
    await d.sleep(500);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .board [data-slot]", null, { timeout: 15000 });
    await d.sleep(1500);
    const UNTIL = `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0 && document.querySelectorAll(".book .strip .mini").length > 3 && [...document.querySelectorAll(".book .stage .spread img")].every((i) => i.complete)`;
    await timer("__book", "click", UNTIL);
    await d.click(".projects .bar .tabs button", "Spreads");
    const opened = await timed("__book");
    // The strip of ~550 spreads scrolled to its end: still only a few drawn.
    await d.evaluate(`(() => { const s = document.querySelector(".book .strip"); s.scrollLeft = s.scrollWidth; s.dispatchEvent(new Event("scroll")); })()`);
    await d.sleep(300);
    const drawn = await d.evaluate(`document.querySelectorAll(".book .strip .mini").length`);
    await d.evaluate(`document.querySelector(".book .stage .spread").focus()`);
    await timer("__step", "keydown", `document.querySelector(".book .strip .mini.on")?.dataset.spread === ${JSON.stringify(big.last)} && document.querySelectorAll(".book .stage .spread [data-frame]").length > 0`);
    await d.key("End");
    const stepped = await timed("__step");
    console.log(JSON.stringify({ timings: { slots: big.slots.length, spreads: big.spreads, layoutCallMs: big.layoutMs, openSpreadsMs: opened, endKeyMs: stepped, stripDrawn: drawn } }));
    check("1000 slots: the book opens from the sequence in under 300 ms", opened >= 0 && opened < 300, { opened });
    check("1000 slots: the strip draws only the spreads near the screen", drawn > 0 && drawn < 40, { drawn });

    for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`);
    await d.evaluate(`${ROOM}; ${keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`}`);
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
