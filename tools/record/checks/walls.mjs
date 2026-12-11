// P5b of Projects: an exhibition's walls. Makes a project of 24 photos in two chapters of
// 12, makes walls with + Walls (its tab opens: two walls, a chapter each, what has no room
// listed), adds a wall, sets a wall to two rows, drags a print (no call to the backend while
// it moves, its centre snapped to the centre line, the wall pinned), nudges it on by the
// arrows and undoes drag and nudges in one Ctrl+Z, trades two prints by Alt+drag (the order
// is the walls' own: a change vs story, applied to the story from the chip's menu), gives a
// print a standard frame and another a custom one (the print list says so), puts a break
// after a print (the next print starts a wall), switches to one wall at a time and steps
// with the keys, and times opening the walls tab of a 500-slot version. Real mouse and key
// input on the page; the projects are made through the app's own calls and taken away at
// the end.
// Expected: every step ok, the timings, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/walls.mjs --port 9238
const SAID = `document.querySelector(".projects .said")?.innerText ?? ""`;
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;
const PRINT = (slot) => BOX(`.walls-ed .wall [data-slot="${slot}"]`);
const PATCH = `(() => {
  if (window.__fetch) return;
  const real = (window.__fetch = window.fetch);
  Object.assign(window, { __calls: 0, __acts: 0, __inflight: 0 });
  window.fetch = function (url, ...rest) {
    const at = String(url?.url ?? url).match(/^\\w+:\\/\\/ipc\\.localhost\\/([^?#]+)/);
    if (!at) return real.call(this, url, ...rest);
    window.__calls++;
    if (decodeURIComponent(at[1]) === "project_edition_act") window.__acts++;
    window.__inflight++;
    return real.call(this, url, ...rest).finally(() => setTimeout(() => window.__inflight--, 0));
  };
})()`;
const UNPATCH = `(() => { if (window.__fetch) { window.fetch = window.__fetch; delete window.__fetch; } })()`;
const BUDGET_MS = 300;

export default {
  name: "check-walls",
  title: "An exhibition's walls",
  async run(d) {
    // The app may open on another tab (the last one used): the photos' grid first.
    await d.evaluate(`[...document.querySelectorAll("nav.tabs button")].find((b) => b.innerText.trim() === "Photos")?.click()`);
    await d.waitFor(".cell img", null, { timeout: 900000 });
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
    const idle = () => when(`window.__inflight === 0`);
    const said = () => d.evaluate(SAID);
    const saidLike = (re) => poll(async () => re.test(await said()));
    const made = [];
    const ROOM = `["walls-one-wall", "side-off", "project-strip-off", "project-pool-off", "project-view"].forEach((k) => localStorage.removeItem(k))`;
    await d.evaluate(ROOM);
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    try {
      await d.evaluate(PATCH);
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 26 } })).rows;
        const p = await inv("project_create", { name: "Check walls " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const keys = doc.pool.map((e) => e.photo.key);
        const slot = (k) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [k], chosen: k }, note: "" });
        const first = keys.slice(0, 12).map(slot);
        const second = crypto.randomUUID();
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Arrival" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots: first },
          { op: "add_section", id: second, title: "Harbour", after: doc.sequence.sections[0].id },
          { op: "insert_slots", section: second, after: null, slots: keys.slice(12, 24).map(slot) },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, version: p.current, slots: [...first.map((s) => s.id)], spare: keys.slice(24) };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "+ Walls");
      await d.click(".projects .edition-tabs .add", "+ Walls");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Check show", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".walls-ed .wall [data-slot]").length > 0`, timeout: 15000 });
      const editions = await inv("project_editions", { id: setup.id });
      const edition = editions[0]?.id;
      check("walls are made with + Walls, and its tab says Walls:", editions.length === 1 && editions[0].kind === "walls" && /Walls:/.test(await d.evaluate(`document.querySelector(".edition-tabs .tab.on")?.innerText ?? ""`)), editions);
      const lay = () => inv("project_edition_layout", { edition });
      let hung = (await lay()).walls;
      check("a chapter on each of the two walls, the rest listed without a wall", hung.walls.length === 2 && hung.walls.every((w) => w.prints.length > 0) && hung.unplaced.length > 0 && /without a wall/.test(await d.evaluate(`document.querySelector(".walls-ed .top")?.innerText ?? ""`)), {
        counts: hung.walls.map((w) => w.prints.length),
        unplaced: hung.unplaced.length,
      });
      check("the room's strip shows both walls", (await d.evaluate(`document.querySelectorAll(".walls-ed .room .rwall").length`)) === 2);

      // A wall added after the first, then the first hung in two rows.
      await d.click(".walls-ed .room .radd", "+ Wall");
      await idle();
      hung = (await lay()).walls;
      check("+ Wall adds a wall after the one picked, and the story flows onto it", hung.walls.length === 3 && (await d.evaluate(`document.querySelectorAll(".walls-ed .room .rwall").length`)) === 3, { counts: hung.walls.map((w) => w.prints.length) });
      await d.clickAt(...(await d.evaluate(`(() => { const r = document.querySelectorAll(".walls-ed .room .rwall")[0].getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`)));
      const before = (await lay()).walls.walls[0].prints.length;
      await d.choose(".walls-ed .ebar select", "rows");
      await idle();
      hung = (await lay()).walls;
      check("two rows take more prints on the wall", hung.walls[0].arrange.kind.type === "rows" && hung.walls[0].prints.length > before, { before, now: hung.walls[0].prints.length });

      // A drag: no call while it moves; the centre on the centre line; the wall pinned.
      const w0 = hung.walls[0];
      const p = w0.prints[0];
      const at = await d.evaluate(PRINT(p.slot));
      const scale = at.w / p.frame.w;
      const lineY = await d.evaluate(`document.querySelector(".walls-ed .wall .centre").getBoundingClientRect().top`);
      await idle();
      await d.move(at.x, at.y);
      await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x, y: at.y, button: "left", clickCount: 1 });
      const calls0 = await d.evaluate(`window.__calls`);
      const [tx, ty] = [at.x + 60, lineY + 4];
      for (let i = 1; i <= 20; i++) {
        await d.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x + ((tx - at.x) * i) / 20, y: at.y + ((ty - at.y) * i) / 20, button: "left", buttons: 1 });
        await d.sleep(16);
      }
      const mid = (await d.evaluate(`window.__calls`)) - calls0;
      const live = await d.evaluate(`({ sel: !!document.querySelector(".walls-ed .print.sel"), moving: !!document.querySelector(".walls-ed .print.moving") })`);
      await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: tx, y: ty, button: "left", clickCount: 1 });
      check("no call to the backend while a print is dragged, the print drawn where it goes", mid === 0 && live.moving, { mid, live, at });
      await idle();
      hung = (await lay()).walls;
      const moved = hung.walls[0].prints.find((x) => x.slot === p.slot);
      const centreY = hung.walls[0].height_mm - hung.hang.centre_mm;
      check("the print moved, its centre snapped to the centre line", moved.offset[0] !== 0 && Math.abs(moved.frame.y + moved.frame.h / 2 - centreY) < 1, { offset: moved.offset, scale });
      check("moving a print pins its wall, and says so", hung.walls[0].pinned && (await saidLike(/pinned now/)), await said());
      // Nudged on by the arrows (one call once they stop), then drag and nudges undone at once.
      await d.key("ArrowRight");
      await d.key("ArrowRight", { modifiers: 8 });
      await poll(async () => (await lay()).walls.walls[0].prints.find((x) => x.slot === p.slot).offset[0] === moved.offset[0] + 60, 4000);
      const nudged = (await lay()).walls.walls[0].prints.find((x) => x.slot === p.slot);
      check("→ then Shift+→ nudge 1 cm and 5 cm", nudged.offset[0] === moved.offset[0] + 60, { was: moved.offset, now: nudged.offset });
      await d.key("z", { modifiers: 2 });
      await idle();
      hung = (await lay()).walls;
      check("one Ctrl+Z undoes the drag and its nudges, and the wall follows the story again", !hung.walls[0].pinned && hung.walls[0].prints[0].offset[0] === 0, { pinned: hung.walls[0].pinned, offset: hung.walls[0].prints[0].offset });

      // Alt+drag onto the next print: the two trade places.
      const [a, b] = [hung.walls[0].prints[0], hung.walls[0].prints[1]];
      const [pa, pb] = [await d.evaluate(PRINT(a.slot)), await d.evaluate(PRINT(b.slot))];
      await d.drag(pa.x, pa.y, pb.x, pb.y, { modifiers: 1 });
      await idle();
      hung = (await lay()).walls;
      check("Alt+drag onto another print trades their places", hung.walls[0].prints[0].slot === b.slot && hung.walls[0].prints[1].slot === a.slot, hung.walls[0].prints.slice(0, 2).map((x) => x.slot));
      const chip = await d.evaluate(`document.querySelector(".walls-ed .top .chip.removed")?.innerText ?? ""`);
      check("the trade is a change against the story", /change/.test(chip), chip);
      await d.click(".walls-ed .top .chip.removed", null);
      await d.waitFor(".menu button", "Apply to story");
      await d.click(".menu button", "Apply to story");
      await idle();
      const story = (await inv("project_doc", { version: setup.version })).doc.sequence.sections[0].slots.map((s) => s.id);
      check("Apply to story makes the order the story's", story[0] === b.slot && story[1] === a.slot, story.slice(0, 2));

      // Frames: a standard one, and a custom one.
      hung = (await lay()).walls;
      const [f1, f2] = [hung.walls[0].prints[0], hung.walls[0].prints[1]];
      await d.clickAt(...Object.values(await d.evaluate(`(() => { const r = document.querySelector('.walls-ed .wall [data-slot="${f1.slot}"]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`)));
      await d.waitFor(".walls-ed .pbar button", "30×40");
      await d.click(".walls-ed .pbar button", "30×40");
      await idle();
      const pf2 = await d.evaluate(PRINT(f2.slot));
      await d.clickAt(pf2.x, pf2.y);
      await d.waitFor(".walls-ed .pbar", null);
      await d.evaluate(`(() => { const [w, h] = document.querySelectorAll(".walls-ed .pbar input"); for (const [el, v] of [[w, "40"], [h, "90"]]) { el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); } })()`);
      await d.click(".walls-ed .pbar button", "Custom");
      await idle();
      hung = (await lay()).walls;
      const g = (slot) => hung.walls.flatMap((w) => w.prints).find((x) => x.slot === slot);
      check("a print takes a standard frame of its own, turned with the photo", g(f1.slot).own_size?.type === "standard" && Math.min(...g(f1.slot).glass) === 300, g(f1.slot).glass);
      check("a print takes a custom frame, as given", g(f2.slot).own_size?.type === "custom" && g(f2.slot).glass[0] === 400 && g(f2.slot).glass[1] === 900, g(f2.slot).glass);
      await d.click(".walls-ed .top button", "Print list");
      await d.waitFor(".walls-ed .panel.list", null);
      const list = await d.evaluate(`document.querySelector(".walls-ed .panel.list")?.innerText ?? ""`);
      check("the print list says the frames, the custom one marked", /40 × 90 cm/.test(list) && /own/.test(list), list.slice(0, 200));
      await d.click(".walls-ed .panel.list button", "Close");

      // Several prints picked (Ctrl+click): the print bar sizes them all at once.
      const pf1m = await d.evaluate(PRINT(f1.slot));
      await d.clickAt(pf1m.x, pf1m.y);
      const pf2m = await d.evaluate(PRINT(f2.slot));
      await d.clickAt(pf2m.x, pf2m.y, { modifiers: 2 });
      await d.waitFor(".walls-ed .pbar b", "2 prints picked");
      await d.click(".walls-ed .pbar button", "50×70");
      await idle();
      hung = (await lay()).walls;
      check("Ctrl+click picks two prints, and the bar gives both a 50×70 frame", [f1.slot, f2.slot].every((sl) => g(sl).own_size?.type === "standard" && Math.max(...g(sl).glass) === 700), [g(f1.slot).glass, g(f2.slot).glass]);
      await d.key("Escape");

      // A photo of the pool dropped on the (pinned) wall, right of the first print: into the
      // story after it, and on the wall after it; one Ctrl+Z takes both back.
      const spare = setup.spare[0];
      await d.evaluate(`document.querySelector('.pool [data-key="${spare}"]')?.scrollIntoView({ block: "center" })`);
      const tile = await d.evaluate(BOX(`.pool [data-key="${spare}"]`));
      const onto = await d.evaluate(PRINT(f1.slot));
      check("the wall is pinned before the drop", hung.walls[0].pinned);
      await d.dragDrop(tile.x, tile.y, onto.right - 2, onto.y);
      await idle();
      const storyNow = (await inv("project_doc", { version: setup.version })).doc.sequence.sections[0].slots;
      const added = storyNow[1];
      hung = (await lay()).walls;
      check("a pool photo dropped on a wall goes into the story after the print it is dropped right of", added?.kind?.chosen === spare && storyNow[0].id === f1.slot, {
        spare, f1: f1.slot, story: storyNow.slice(0, 4).map((x) => [x.id.slice(0, 8), x.kind.chosen]), wall: hung.walls[0].prints.slice(0, 4).map((x) => x.slot.slice(0, 8)),
        said: await said(), onto, tile,
      });
      check("the pinned wall keeps it, after that print", hung.walls[0].prints[1]?.slot === added?.id, hung.walls[0].prints.slice(0, 3).map((x) => x.slot));
      await d.evaluate(`document.querySelector(".walls-ed .wall").focus()`);
      await d.key("z", { modifiers: 2 });
      await idle();
      const storyBack = (await inv("project_doc", { version: setup.version })).doc.sequence.sections[0].slots;
      hung = (await lay()).walls;
      check("one Ctrl+Z takes the photo out of the story and off the wall", !storyBack.some((x) => x.id === added?.id) && !hung.walls[0].prints.some((x) => x.slot === added?.id), { story: storyBack.length });

      // Even gaps: a smaller frame among the larger ones, and every print exactly a gap from
      // the next in its row (a grid leaves the smaller one more room).
      const small = await d.evaluate(PRINT(f1.slot));
      await d.clickAt(small.x, small.y);
      await d.click(".walls-ed .pbar button", "30×40");
      await idle();
      await d.choose(".walls-ed .ebar select", "even");
      await idle();
      hung = (await lay()).walls;
      const ew = hung.walls[0];
      const across = ew.arrange.kind.cols;
      const firstRow = ew.prints.slice(0, across);
      const edges = firstRow.slice(1).map((x, i) => Math.round(x.frame.x - (firstRow[i].frame.x + firstRow[i].frame.w)));
      check("Even gaps: every print of a row exactly the gap from the next, whatever its size", ew.arrange.kind.type === "even" && edges.length > 1 && edges.every((g) => g === ew.arrange.gap_mm) && /exactly a gap/.test(await d.evaluate(`document.querySelector(".walls-ed .ebar .hint")?.innerText ?? ""`)), { edges, gap: ew.arrange.gap_mm, sizes: firstRow.map((x) => x.glass) });

      // A break after the first print: the next starts a new wall (the wall let go first:
      // the trade pinned it, and a pinned wall keeps its prints).
      await d.click(".walls-ed .ebar button", "Reset wall");
      await idle();
      const pf1 = await d.evaluate(PRINT(f1.slot));
      await d.clickAt(pf1.x, pf1.y);
      await d.click(".walls-ed .pbar button", "Break after");
      await idle();
      hung = (await lay()).walls;
      check("a break after a print starts the next wall with the print after it", hung.walls[0].prints.length === 1 && hung.walls[1].prints[0].slot === f2.slot, hung.walls.map((w) => w.prints.length));

      // One wall at a time: tabs, and the keys step through the walls.
      await d.click(".walls-ed .top button", "One wall");
      await d.waitFor(".walls-ed .tabs .wtab", null);
      check("One wall shows tabs in place of the room's strip", !(await d.evaluate(`!!document.querySelector(".walls-ed .room")`)));
      await d.key("Escape");
      await d.evaluate(`document.querySelector(".walls-ed .wall").focus()`);
      await d.key("End");
      const last = await d.evaluate(`[...document.querySelectorAll(".walls-ed .tabs .wtab")].findIndex((t) => t.classList.contains("on"))`);
      check("End shows the last wall", last === hung.walls.length - 1, { last });
      await d.click(".walls-ed .top button", "Room");

      const unnamed = await d.evaluate(`[...document.querySelectorAll(".walls-ed button")].filter((b) => !(b.innerText.trim() || b.getAttribute("aria-label") || b.title)).length`);
      check("every button of the walls has a name", unnamed === 0, { unnamed });

      // 500 slots on walls: the tab opened from the Story tab.
      const big = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 500 } })).rows;
        const p = await inv("project_create", { name: "Check walls 500" });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }], label: "500", coalesce: null });
        const e = await inv("project_edition_create", { id: p.id, name: "Big show", version: null, kind: "walls" });
        const walls = [];
        for (let i = 0; i < 12; i++) walls.push({ action: "add_wall", before: null, name: "Wall " + (i + 3), width_mm: 20000, height_mm: 3000 });
        await inv("project_edition_act", { edition: e.edition, actions: walls, label: "walls" });
        const t0 = performance.now();
        const l = await inv("project_edition_layout", { edition: e.edition });
        const layoutMs = performance.now() - t0;
        localStorage.setItem("project", p.id);
        localStorage.setItem("project-tab:" + p.id, "story");
        return { id: p.id, slots: slots.length, hung: l.walls.walls.reduce((n, w) => n + w.prints.length, 0), layoutMs: Math.round(layoutMs) };
      })()`);
      made.push(big.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .tab", "Big show", { timeout: 15000 });
      await when(`window.__inflight === 0`, 15000);
      await d.evaluate(`(() => {
        window.__open = null;
        addEventListener("click", () => {
          const t0 = performance.now();
          const wait = () => document.querySelectorAll(".walls-ed .wall [data-slot]").length > 0 && document.querySelectorAll(".walls-ed .room .rwall").length > 3
            ? requestAnimationFrame(() => requestAnimationFrame(() => (window.__open = performance.now() - t0)))
            : requestAnimationFrame(wait);
          wait();
        }, { capture: true, once: true });
      })()`);
      await d.click(".projects .edition-tabs .tab", "Big show");
      let openMs = null;
      try {
        await d.waitFor(null, null, { fn: `window.__open !== null`, timeout: 15000 });
        openMs = Math.round(await d.evaluate(`window.__open`));
      } catch {}
      console.log(JSON.stringify({ timings: { slots: big.slots, hung: big.hung, layoutCallMs: big.layoutMs, openWallsMs: openMs, budgetMs: BUDGET_MS } }));
      check(`500 slots: the walls tab opens (budget ${BUDGET_MS} ms, fails past 3×)`, openMs !== null && openMs < 3 * BUDGET_MS, { openMs, withinBudget: openMs !== null && openMs < BUDGET_MS });
    } finally {
      await d.evaluate(UNPATCH).catch(() => {});
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(`${ROOM}; ${keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`}`).catch(() => {});
      // The projects made are gone: the window leaves them (the Photos tab), so nothing is
      // left showing one.
      await d.evaluate(`[...document.querySelectorAll("nav.tabs button")].find((b) => b.innerText.trim() === "Photos")?.click()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
