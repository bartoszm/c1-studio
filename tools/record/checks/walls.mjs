// P5b of Projects: an exhibition's walls. Makes a project of 24 photos in two chapters of
// 12, makes walls with + Walls (its tab opens: two walls, a chapter each, what has no room
// listed), adds a wall, sets a wall to two rows, drags a print (no call to the backend while
// it moves, its centre snapped to the centre line, the wall pinned), nudges it on by the
// arrows and undoes drag and nudges in one Ctrl+Z, trades two prints by Alt+drag (the order
// is the walls' own: a change vs story, applied to the story from the chip's menu), adds a
// library frame by its long edge in Frames ▾ and gives it to a print (copied into the show;
// one Ctrl+Z takes it back), gives another a square frame of the show's own with no mat that
// crops (Fit marks and the print list say so), frames two picked prints at once, draws
// the Dimensions (the centre line, the clear room, a picked print's distances), gives two
// prints a mat of their own in Adjust (undone, reset, then saved as a frame), puts a break
// after a print (the next print starts a wall), switches to one wall at a time and steps
// with the keys, uses a print's right-click menu (the pick kept, Frame beside it inside the
// window, the menu key), gives every print of a wall one frame, opens Adjust by a
// double-click, types in the wall's settings (⚙) and presses the wall (what was typed is
// taken), has Settings' new walls in a second exhibition, and times opening the walls tab of a 500-slot version. Real mouse and key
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
  Object.assign(window, { __calls: [], __acts: 0, __inflight: 0 });
  window.fetch = function (url, ...rest) {
    const at = String(url?.url ?? url).match(/^\\w+:\\/\\/ipc\\.localhost\\/([^?#]+)/);
    if (!at) return real.call(this, url, ...rest);
    const name = decodeURIComponent(at[1]);
    window.__calls.push(name);
    if (name === "project_edition_act") window.__acts++;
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
    const item = async (text) => {
      await d.waitFor(".menu button", text);
      await d.click(".menu button", text);
    };
    const view = async (name) => (await d.click(".walls-ed .top button", "View"), item(name));
    const frame = async (name) => (await d.click(".walls-ed .pbar button", "Frame"), item(name));
    const layoutTo = async (name) => (await d.click(".walls-ed .ebar button.toggle", "▾"), item(name));
    /** Types `v` over what a field holds, the field left as it is (not taken yet). */
    const over = async (selector, v) => {
      const at = await d.evaluate(BOX(selector));
      await d.clickAt(at.x, at.y);
      await d.key("a", { modifiers: 2 });
      await d.type(v, 10);
    };
    const fill = async (selector, v) => (await over(selector, v), d.key("Enter"));
    /** Settings › Walls: the new walls' size, layout and gap. */
    const newWalls = async (w, h, layout, gap) => {
      await d.click('button[aria-label="Settings"]');
      await d.waitFor("#tab-walls", null);
      await d.click("#tab-walls");
      await fill('#panel-walls input[aria-label="New wall width, cm"]', w);
      await fill('#panel-walls input[aria-label="New wall height, cm"]', h);
      await d.choose("#panel-walls select", layout);
      await fill('#panel-walls input[aria-label="New wall gap, cm"]', gap);
      await d.key("Escape");
    };
    let settingsMoved = false;
    /** The library frame the check adds (taken out at the end). */
    let libMade = null;
    const ROOM = `["walls-one-wall", "walls-dims", "walls-fit-marks", "side-off", "project-strip-off", "project-pool-off", "project-view"].forEach((k) => localStorage.removeItem(k))`;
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
      const secondId = hung.walls[1].id;
      await d.click(".walls-ed .insert-wall", "Insert after");
      await idle();
      hung = (await lay()).walls;
      check("+ Wall adds a wall after the one picked, and the story flows onto it", hung.walls.length === 3 && hung.walls[2].id === secondId && (await d.evaluate(`document.querySelectorAll(".walls-ed .room .rwall").length`)) === 3, { counts: hung.walls.map((w) => w.prints.length) });
      await d.clickAt(...(await d.evaluate(`(() => { const r = document.querySelectorAll(".walls-ed .room .rwall")[0].getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`)));
      const before = (await lay()).walls.walls[0].prints.length;
      await layoutTo("Rows");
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
      await d.evaluate(`void (window.__calls.length = 0)`);
      const [tx, ty] = [at.x + 60, lineY + 4];
      for (let i = 1; i <= 20; i++) {
        await d.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x + ((tx - at.x) * i) / 20, y: at.y + ((ty - at.y) * i) / 20, button: "left", buttons: 1 });
        await d.sleep(16);
      }
      // Not the drag's: the catalog's own reads (an index still busy after a cold start), and
      // the tabs' counts, read a while after the last change.
      const mid = (await d.evaluate(`window.__calls`)).filter((c) => /^(project|library)_/.test(c) && c !== "project_editions");
      const live = await d.evaluate(`({ sel: !!document.querySelector(".walls-ed .print.sel"), moving: !!document.querySelector(".walls-ed .print.moving") })`);
      await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: tx, y: ty, button: "left", clickCount: 1 });
      check("no call to the backend while a print is dragged, the print drawn where it goes", mid.length === 0 && live.moving, { mid, live, at });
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

      // Room settings ▾ keeps the wall's requirements and picks the show's frame; frames are set apart.
      await d.click(".walls-ed .top button", "Room settings");
      await d.waitFor(".walls-ed .panel", "Centre line");
      const hangText = await d.evaluate(`document.querySelector('.walls-ed .panel[aria-label="Room settings"]')?.innerText ?? ""`);
      check("Room settings ▾ has no mat or frame face, and picks the show's frame", !/Mat at least|Frame face/.test(hangText) && /The show's frame/.test(hangText), hangText.slice(0, 200));
      await d.click('.walls-ed .panel[aria-label="Room settings"] button', "Cancel");
      check("Cancel closes Room settings and restores focus to its opener", await when(`!document.querySelector('.walls-ed .panel[aria-label="Room settings"]') && document.activeElement?.textContent?.includes('Room settings')`));

      // A library frame by its long edge, added in Frames ▾.
      const typeIn = (label, v) => d.evaluate(`(() => { const el = document.querySelector('.walls-ed .panel.frames input[aria-label="${label}"]'); el.value = ${JSON.stringify(v)}; el.dispatchEvent(new Event("input", { bubbles: true })); })()`);
      await d.click(".walls-ed .top button", "Frames");
      await d.waitFor('.walls-ed .panel.frames section[aria-label="Library frames"] .item', null);
      await d.click('.walls-ed .panel.frames section[aria-label="Library frames"] button', "New frame");
      await d.waitFor(".walls-ed .panel.frames .editor", null);
      await typeIn("Frame name", "Check long edge 40");
      await d.click(".walls-ed .panel.frames .editor button", "Long edge");
      await typeIn("Long edge, cm", "40");
      await typeIn("Mat, cm", "3");
      await d.click(".walls-ed .panel.frames .editor button", "Add");
      await d.waitFor('.walls-ed .panel.frames section[aria-label="Library frames"] .item', "Check long edge 40");
      const libFrame = (await inv("library_get")).frames.find((f) => f.name === "Check long edge 40");
      libMade = libFrame?.id ?? null;
      check("a frame by its long edge is kept in the library", libFrame?.size?.type === "long_edge" && libFrame.size.long_mm === 400 && libFrame.mat_mm === 30, libFrame);
      await d.click(".walls-ed .panel.frames button", "Close");

      // Used on a print from the print bar: copied into the show, the short side rounded up
      // to a whole cm; one Ctrl+Z takes both back.
      hung = (await lay()).walls;
      const [f1, f2] = [hung.walls[0].prints[0], hung.walls[0].prints[1]];
      const g = (slot) => hung.walls.flatMap((w) => w.prints).find((x) => x.slot === slot);
      const useLib = async () => {
        const at = await d.evaluate(PRINT(f1.slot));
        await d.clickAt(at.x, at.y);
        await frame("Check long edge 40");
        await idle();
        hung = (await lay()).walls;
      };
      await useLib();
      const p1 = g(f1.slot);
      const [lo, sh] = [Math.max(p1.frame.w, p1.frame.h), Math.min(p1.frame.w, p1.frame.h)];
      check("a library frame on a print: its own, the outer long edge 40 cm, the short side whole cm, the face inside", p1.own_frame && lo === 400 && sh % 10 === 0 && sh >= Math.round(300 / 1.5 + 100) && Math.max(...p1.glass) === 360, { frame: [p1.frame.w, p1.frame.h], glass: p1.glass });
      await d.evaluate(`document.querySelector(".walls-ed .wall").focus()`);
      await d.key("z", { modifiers: 2 });
      await idle();
      hung = (await lay()).walls;
      check("one Ctrl+Z takes the frame off the print and out of the show", !g(f1.slot).own_frame && !(await lay()).walls.walls.flatMap((w) => w.prints).some((x) => x.frame_id === p1.frame_id), g(f1.slot).frame_id);
      await useLib();

      // A frame of the show's own, square with no mat, filled: the photo cropped, and so marked.
      const at2 = await d.evaluate(PRINT(f2.slot));
      await d.clickAt(at2.x, at2.y);
      await frame("New frame");
      await d.waitFor(".walls-ed .panel.frames .editor", null);
      await typeIn("Frame name", "Check square");
      await typeIn("Frame width, cm", "40");
      await typeIn("Frame height, cm", "40");
      await typeIn("Mat, cm", "0");
      await d.click(".walls-ed .panel.frames .editor button", "Fill");
      await d.click(".walls-ed .panel.frames .editor button", "Add");
      await idle();
      hung = (await lay()).walls;
      const p2 = g(f2.slot);
      check("a new frame for the print: 40 cm square outside (the face inside, as Settings has it), no mat, the photo fills it, cropped", p2.own_frame && p2.frame.w === 400 && p2.frame.h === 400 && p2.glass[0] === 360 && p2.opening.w === 360 && p2.crop > 0.2, { frame: [p2.frame.w, p2.frame.h], glass: p2.glass, crop: p2.crop });
      const mixed = hung.walls[0].prints;
      check("frames mix on one wall: with a mat and without", mixed.some((x) => x.opening.w === x.glass[0]) && mixed.some((x) => x.opening.w < x.glass[0] - 10), mixed.slice(0, 4).map((x) => [x.glass, [x.opening.w, x.opening.h]]));
      if (await d.evaluate(`!!document.querySelector(".walls-ed .panel.frames")`)) await d.click(".walls-ed .panel.frames button", "Close");
      // Settings › Walls: new frames take the glass's size instead; back again.
      const flipOuter = async () => {
        await d.click('button[aria-label="Settings"]');
        await d.waitFor("#tab-walls", null);
        await d.click("#tab-walls");
        await d.click("#panel-walls label", "outer edge");
        await d.key("Escape");
      };
      await flipOuter();
      await d.click(".walls-ed .top button", "Frames");
      await d.click('.walls-ed .panel.frames section[aria-label="Library frames"] button', "New frame");
      await d.waitFor(".walls-ed .panel.frames .editor", null);
      const glassOn = await d.evaluate(`[...document.querySelectorAll('.walls-ed .panel.frames .editor [aria-label="The size is"] button')].find((b) => b.classList.contains("on"))?.innerText ?? ""`);
      check("with Settings › Walls off, a new frame's size is the glass's", glassOn === "Glass", glassOn);
      await d.click(".walls-ed .panel.frames .editor button", "Cancel");
      await d.click(".walls-ed .panel.frames button", "Close");
      await flipOuter();
      await view("Fit marks");
      await view("Zoom in");
      check("Zoom in enlarges the wall and makes its stage scrollable", await d.evaluate(`(() => { const s = document.querySelector('.walls-ed .stage'), w = document.querySelector('.walls-ed .stage .wall')?.getBoundingClientRect(); return !!s?.classList.contains('zoomed') && (w?.width > s.clientWidth || w?.height > s.clientHeight); })()`));
      const panSpot = await d.evaluate(`(() => { const s = document.querySelector('.walls-ed .stage'), r = s.getBoundingClientRect(); for (let y = r.top + 30; y < r.bottom - 10; y += 20) for (let x = r.left + 30; x < r.right - 10; x += 20) if (document.elementFromPoint(x, y)?.classList.contains('wall')) return { x, y, left: s.scrollLeft, top: s.scrollTop }; return null; })()`);
      if (panSpot) await d.drag(panSpot.x, panSpot.y, panSpot.x - 24, panSpot.y - 24);
      check("dragging the wall background pans its zoomed view", !!panSpot && await d.evaluate(`(() => { const s = document.querySelector('.walls-ed .stage'); return s.scrollLeft > ${panSpot?.left ?? 0} || s.scrollTop > ${panSpot?.top ?? 0}; })()`));
      await view("Fit wall");
      check("Fit wall returns to the available space", await d.evaluate(`!document.querySelector('.walls-ed .stage.zoomed')`));
      await d.waitFor(`.walls-ed .wall [data-slot="${f2.slot}"] .fitmark`, "cropped");
      check("Fit marks: the cropped print says so", true);
      await d.click(".walls-ed .top button", "Print list");
      await d.waitFor(".walls-ed .panel.list", null);
      const list = await d.evaluate(`document.querySelector(".walls-ed .panel.list")?.innerText ?? ""`);
      check("the print list names the frames and says the crop", /Check square/.test(list) && /Check long edge 40/.test(list) && /cropped \d+%/.test(list), list.slice(0, 300));
      await d.key("Escape");
      check("Escape closes Print list and restores its opener", await when(`!document.querySelector(".walls-ed .panel.list") && document.activeElement?.textContent.includes("Print list")`, 1500));
      await view("Fit marks");

      // Several prints picked (Ctrl+click): the print bar frames them all at once.
      const pf1m = await d.evaluate(PRINT(f1.slot));
      await d.clickAt(pf1m.x, pf1m.y);
      const pf2m = await d.evaluate(PRINT(f2.slot));
      await d.clickAt(pf2m.x, pf2m.y, { modifiers: 2 });
      await d.waitFor(".walls-ed .pbar b", "2 prints picked");
      await d.click(".walls-ed .pbar button", "Frame");
      const first = await d.evaluate(`document.querySelector('.menu [role="menuitemradio"]')?.innerText ?? ""`);
      check("the Frame menu starts with the frame used last", /Check square/.test(first) && /last used/.test(first), first);
      await item("★");
      await idle();
      hung = (await lay()).walls;
      check("Ctrl+click picks two prints, and the bar gives both the show's frame", [f1.slot, f2.slot].every((sl) => !g(sl).own_frame && Math.max(g(sl).frame.w, g(sl).frame.h) === 700), [g(f1.slot).glass, g(f2.slot).glass]);
      await d.key("Escape");

      // Dimensions: the centre line says what it measures; the toggle draws the wall's size,
      // the hang's rules and the picked print's distances.
      const centreLabel = await d.evaluate(`document.querySelector(".walls-ed .centre-label")?.innerText ?? ""`);
      check("the centre line is labelled on the line, not in a corner", /145 cm above the floor/.test(centreLabel) && !(await d.evaluate(`!!document.querySelector(".walls-ed .floor-label")`)), centreLabel);
      const dimTexts = () => d.evaluate(`[...document.querySelectorAll(".walls-ed .dims text")].map((t) => t.textContent)`);
      await view("Dimensions");
      await d.waitFor(".walls-ed .dims text", "centre 145 cm");
      const rules = await dimTexts();
      check("Dimensions draw the wall's size, the centre line above the floor and the room kept clear", rules.includes("centre 145 cm") && rules.filter((t) => /^clear /.test(t)).length >= 2 && rules.includes(`${hung.walls[0].width_mm / 10} cm`), rules);
      const pd = await d.evaluate(PRINT(f1.slot));
      await d.clickAt(pd.x, pd.y);
      const top = `top ${Math.round(hung.walls[0].height_mm - g(f1.slot).frame.y) / 10} cm`;
      await d.waitFor(".walls-ed .dims text", "top ");
      const withPick = await dimTexts();
      check("a picked print shows its size and its top above the floor", withPick.includes(top) && withPick.includes(`${Math.round(g(f1.slot).frame.w) / 10} cm`), { top, withPick });
      await view("Dimensions");
      await d.key("Escape");

      // Adjust: two prints get a narrower mat of their own, with no new frame; one Ctrl+Z
      // takes it back; Reset to frame; then their framing saved as a frame they hang in.
      const was = [g(f1.slot), g(f2.slot)];
      const pickTwo = async () => {
        const a1 = await d.evaluate(PRINT(f1.slot));
        await d.clickAt(a1.x, a1.y);
        const a2 = await d.evaluate(PRINT(f2.slot));
        await d.clickAt(a2.x, a2.y, { modifiers: 2 });
        await d.waitFor(".walls-ed .pbar b", "2 prints picked");
      };
      const typeMat = async (v) => {
        await d.evaluate(`(() => { const el = document.querySelector('.walls-ed [aria-label="Adjust framing"] input[aria-label="Mat, cm"]'); el.value = ${JSON.stringify(v)}; el.dispatchEvent(new Event("input", { bubbles: true })); el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
        await idle();
        hung = (await lay()).walls;
      };
      await pickTwo();
      await d.click(".walls-ed .pbar button", "Adjust");
      await d.waitFor('.walls-ed [aria-label="Adjust framing"]', null);
      await typeMat("2");
      const frames0 = new Set(hung.walls.flatMap((w) => w.prints).map((x) => x.frame_id)).size;
      check("Adjust: a mat of their own for two prints, the glass kept, the opening bigger, no frame made", [0, 1].every((i) => { const n = g([f1, f2][i].slot); return n.own.includes("mat") && n.glass.join() === was[i].glass.join() && n.opening.w > was[i].opening.w && !n.own_frame; }) && frames0 <= 3, [g(f1.slot).own, g(f1.slot).opening.w, was[0].opening.w]);
      await d.evaluate(`document.querySelector(".walls-ed .wall").focus()`);
      await d.key("z", { modifiers: 2 });
      await idle();
      hung = (await lay()).walls;
      check("one Ctrl+Z takes the two mats back", !g(f1.slot).own.length && !g(f2.slot).own.length, [g(f1.slot).own, g(f2.slot).own]);
      await pickTwo();
      if (!(await d.evaluate(`!!document.querySelector('.walls-ed [aria-label="Adjust framing"]')`))) await d.click(".walls-ed .pbar button", "Adjust");
      await d.waitFor('.walls-ed [aria-label="Adjust framing"]', null);
      await typeMat("2");
      await d.click('.walls-ed [aria-label="Adjust framing"] button', "Reset to frame");
      await idle();
      hung = (await lay()).walls;
      check("Reset to frame: framed as their frame again", !g(f1.slot).own.length && !g(f2.slot).own.length);
      // The face is being typed while the mat's change is made: what is typed stays.
      const faceField = (v) => `(() => { const el = document.querySelector('.walls-ed [aria-label="Adjust framing"] input[aria-label="Face, cm"]'); const was = el.value; ${v === undefined ? "" : `el.value = ${JSON.stringify(v)}; el.dispatchEvent(new Event("input", { bubbles: true }));`} return was; })()`;
      const typing = typeMat("2");
      const face0 = await d.evaluate(faceField("1.5"));
      await typing;
      const typed = await d.evaluate(faceField(face0));
      check("a mat made leaves the face being typed as it is", typed === "1.5" && g(f1.slot).own.join() === "mat", { typed, own: g(f1.slot).own });
      await d.click('.walls-ed [aria-label="Adjust framing"] button', "Save as frame");
      const autoNamed = await d.evaluate(`document.querySelector('.walls-ed [aria-label="Adjust framing"] input[aria-label="Frame name"]')?.value ?? ""`);
      await d.click('.walls-ed [aria-label="Adjust framing"] button', "Save");
      await idle();
      hung = (await lay()).walls;
      const s1 = g(f1.slot), s2 = g(f2.slot);
      check("Save as frame: named from what it is, both prints in it, nothing of their own", autoNamed === "50×70, mat 2" && s1.own_frame && s1.frame_id === s2.frame_id && !s1.own.length && !s2.own.length && s1.opening.w > was[0].opening.w, { autoNamed, own: s1.own });
      await d.evaluate(`document.querySelector('.walls-ed [aria-label="Adjust framing"] button[aria-label="Close"]')?.click()`);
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
      await frame("30×40, mat 5");
      await idle();
      await layoutTo("Even gaps");
      await idle();
      hung = (await lay()).walls;
      const ew = hung.walls[0];
      const across = ew.arrange.kind.cols;
      const firstRow = ew.prints.slice(0, across);
      const edges = firstRow.slice(1).map((x, i) => Math.round(x.frame.x - (firstRow[i].frame.x + firstRow[i].frame.w)));
      check("Even gaps: every print of a row exactly the gap from the next, whatever its size", ew.arrange.kind.type === "even" && edges.length > 1 && edges.every((g) => g === ew.arrange.gap_mm) && /exactly a gap/.test(await d.evaluate(`document.querySelector(".walls-ed .ebar button.toggle")?.title ?? ""`)), { edges, gap: ew.arrange.gap_mm, sizes: firstRow.map((x) => x.glass) });

      // Every print of the wall in the picked one's frame, in one step.
      const framesOf = async () => Object.fromEntries((await lay()).walls.walls.flatMap((w) => w.prints).map((x) => [x.slot, x.frame_id]));
      const others = await framesOf();
      await frame("to every print on this wall");
      await idle();
      const allIn = await framesOf();
      check("Apply to every print: all the wall's prints in the picked one's frame", ew.prints.length > 1 && ew.prints.some((x) => others[x.slot] !== others[f1.slot]) && ew.prints.every((x) => allIn[x.slot] === others[f1.slot]), ew.prints.map((x) => [others[x.slot], allIn[x.slot]]));
      await d.key("z", { modifiers: 2 });
      await idle();
      const undone = await framesOf();
      check("one Ctrl+Z gives each its own frame back", ew.prints.every((x) => undone[x.slot] === others[x.slot]));

      // The right-click menu: on one of the prints picked it keeps the pick, on another it
      // picks that one; Frame opens beside it, inside the window.
      const menuText = () => d.evaluate(`document.querySelector(".menu")?.innerText ?? ""`);
      const rightClick = async (slot) => {
        const at = await d.evaluate(PRINT(slot));
        await d.clickAt(at.x, at.y, { button: "right" });
        await d.waitFor(".menu button", "Leave out");
      };
      await pickTwo();
      await rightClick(f2.slot);
      const several = await d.evaluate(`({ text: document.querySelector(".menu-title")?.innerText, off: [...document.querySelectorAll(".menu button:disabled")].map((b) => b.innerText) })`);
      await d.key("Escape");
      check("a right-click on one of two prints picked is about both; Esc leaves them picked", /^2 prints/.test(several.text) && several.off.join() === "Break after" && !(await menuText()) && /2 prints picked/.test(await d.evaluate(`document.querySelector(".walls-ed .pbar")?.innerText ?? ""`)), several);
      const end = (await lay()).walls.walls[0].prints.reduce((a, b) => (b.frame.x > a.frame.x ? b : a));
      await rightClick(end.slot);
      const alone = await d.evaluate(`document.querySelector(".menu-title")?.innerText ?? ""`);
      check("a right-click on another print picks it alone", alone.startsWith(`${end.number}. `), alone);
      const on = await d.evaluate(BOX('.menu .submenu > button'));
      await d.move(on.x, on.y);
      await d.waitFor(".menu .menu button", "Edit frames");
      const [outer, inner] = [await d.evaluate(BOX(".menu")), await d.evaluate(BOX(".menu .menu"))];
      const win = await d.evaluate(`({ w: innerWidth, h: innerHeight })`);
      check("Frame ▸ opens beside the menu, inside the window", inner.left >= 0 && inner.top >= 0 && inner.right <= win.w && inner.bottom <= win.h && (inner.left >= outer.right - 6 || inner.right <= outer.left + 6), { outer, inner, win });
      const into = await d.evaluate(BOX('.menu .menu [role="menuitemradio"]'));
      await d.move(into.x, into.y);
      await d.sleep(400);
      check("the submenu stays while the pointer is in it", await d.evaluate(`!!document.querySelector(".menu .menu")`));
      await d.key("Escape");
      // From the keyboard: the menu key on the wall, ↓ and → into Frame, ← out, Esc.
      await d.evaluate(`document.querySelector(".walls-ed .wall").focus()`);
      await d.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "F10", code: "F10", windowsVirtualKeyCode: 121, modifiers: 8 });
      await d.send("Input.dispatchKeyEvent", { type: "keyUp", key: "F10", code: "F10", windowsVirtualKeyCode: 121, modifiers: 8 });
      const byKey = await when(`document.activeElement?.closest(".menu") && document.activeElement.innerText`, 1500);
      check("Shift+F10 opens the picked print's menu, its first item focused", /^Frame/.test(byKey ?? ""), byKey);
      if (byKey) {
        await d.key("ArrowRight");
        const inSub = await when(`!!document.activeElement?.closest(".menu .menu")`, 1500);
        await d.key("ArrowLeft");
        const back = await when(`!document.querySelector(".menu .menu") && document.activeElement?.innerText`, 1500);
        await d.key("ArrowDown");
        const next = await d.evaluate(`document.activeElement?.innerText ?? ""`);
        check("→ goes into Frame, ← comes back, ↓ goes on", inSub && /^Frame/.test(back ?? "") && /^Adjust/.test(next), { inSub, back, next });
      }
      await d.key("Escape");
      check("Esc closes the menu", !(await menuText()));
      // An undo under an open menu takes its print off the wall: the menu goes with it, and
      // the keys are the wall's again.
      const gone = (await lay()).walls.walls[0].prints[1].slot;
      const onWall = async () => (await lay()).walls.walls.flatMap((w) => w.prints).some((x) => x.slot === gone);
      await inv("project_edition_act", { edition, actions: [{ action: "leave_out", slots: [gone] }], label: "setup" });
      await inv("project_edition_act", { edition, actions: [{ action: "bring_back", slots: [gone] }], label: "setup" });
      await rightClick(gone);
      await d.key("z", { modifiers: 2 });
      const closed = await when(`!document.querySelector(".menu") && !!document.activeElement?.closest(".walls-ed")`, 3000);
      check("an undo that takes the menu's print away closes the menu", closed && !(await onWall()), { closed });
      await d.key("z", { modifiers: 2 });
      await poll(onWall);
      await idle();

      // A double-click opens Adjust for the print.
      const dbl = await d.evaluate(PRINT(f1.slot));
      const offsets = (await lay()).walls.walls[0].prints.map((x) => x.offset);
      await d.clickAt(dbl.x, dbl.y);
      for (const type of ["mousePressed", "mouseReleased"]) await d.send("Input.dispatchMouseEvent", { type, x: dbl.x, y: dbl.y, button: "left", clickCount: 2 });
      await d.waitFor('.walls-ed [aria-label="Adjust framing"]', null);
      check("a double-click on a print opens Adjust, and moves nothing", JSON.stringify((await lay()).walls.walls[0].prints.map((x) => x.offset)) === JSON.stringify(offsets));
      await d.evaluate(`document.querySelector('.walls-ed [aria-label="Adjust framing"] button[aria-label="Close"]')?.click()`);

      // The wall's settings: typed, then the wall pressed: taken, and closed.
      const POP = '.walls-ed [aria-label="Wall settings"][role="dialog"]';
      await d.click(".walls-ed .ebar .wlink", null);
      await d.waitFor(POP, null);
      await fill(`${POP} input[aria-label="Gap, cm"]`, "10");
      await idle();
      const gap = (await lay()).walls.walls[0].arrange.gap_mm;
      await over(`${POP} input[aria-label="Wall width, cm"]`, "600");
      const press = await d.evaluate(BOX(".walls-ed .wall"));
      await d.clickAt(press.right - 4, press.top + 4);
      await idle();
      const wide = (await lay()).walls.walls[0];
      check("the wall's settings: the gap on Enter; a width typed is taken when the wall is pressed, and they close", gap === 100 && wide.width_mm === 6000 && wide.arrange.gap_mm === 100 && !(await d.evaluate(`!!document.querySelector(${JSON.stringify(POP)})`)), { gap, width: wide.width_mm });
      await d.click(".walls-ed .ebar .wlink", null);
      await d.waitFor(POP, null);
      await fill(`${POP} input[aria-label="Wall width, cm"]`, "3");
      const refused = await d.evaluate(`document.querySelector(${JSON.stringify(`${POP} input[aria-label="Wall width, cm"]`)}).value`);
      check("a width no wall can have is put back, and said", refused === "600" && (await saidLike(/50 to 5000 cm/)), { refused, said: await said() });
      await d.key("Escape");
      check("Esc closes the wall's settings and restores focus to its opener", await when(`!document.querySelector(${JSON.stringify(POP)}) && document.activeElement?.classList.contains('wlink')`, 1500));

      // A break after the first print: the next starts a new wall (the wall let go first:
      // the trade pinned it, and a pinned wall keeps its prints).
      await d.click(".walls-ed .ebar button", "Reset wall");
      await idle();
      const pf1 = await d.evaluate(PRINT(f1.slot));
      await d.clickAt(pf1.x, pf1.y);
      await rightClick(f1.slot);
      await item("Break after");
      await idle();
      hung = (await lay()).walls;
      check("a break after a print starts the next wall with the print after it", hung.walls[0].prints.length === 1 && hung.walls[1].prints[0].slot === f2.slot, hung.walls.map((w) => w.prints.length));

      // One wall at a time: tabs, and the keys step through the walls.
      await view("One wall");
      await d.waitFor(".walls-ed .tabs .wtab", null);
      check("One wall shows tabs in place of the room's strip", !(await d.evaluate(`!!document.querySelector(".walls-ed .room")`)));
      await d.key("Escape");
      await d.evaluate(`document.querySelector(".walls-ed .wall").focus()`);
      await d.key("End");
      const last = await d.evaluate(`[...document.querySelectorAll(".walls-ed .tabs .wtab")].findIndex((t) => t.classList.contains("on"))`);
      check("End shows the last wall", last === hung.walls.length - 1, { last });
      await view("Room");

      const unnamed = await d.evaluate(`[...document.querySelectorAll(".walls-ed button")].filter((b) => !(b.innerText.trim() || b.getAttribute("aria-label") || b.title)).length`);
      check("every button of the walls has a name", unnamed === 0, { unnamed });

      // Settings › Walls › New walls: a new exhibition's walls, and + Wall's; walls there are
      // already stay.
      settingsMoved = true;
      await newWalls("400", "280", "even", "12");
      const kept = JSON.stringify((await lay()).walls.walls.map((w) => [w.width_mm, w.height_mm, w.arrange]));
      await d.click(".projects .edition-tabs .add", "+ Walls");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Check like", 10);
      await d.key("Enter");
      await d.waitFor(".walls-ed .name", "Check like");
      await idle();
      const second = (await inv("project_editions", { id: setup.id })).find((e) => e.meta.name === "Check like");
      const priorWalls = (await inv("project_edition_layout", { edition: second.id })).walls.walls;
      await d.click(".walls-ed .room .radd", "+ Wall at end");
      await idle();
      const appended = (await inv("project_edition_layout", { edition: second.id })).walls.walls;
      check("appending preserves both earlier wall positions", priorWalls.every((w, i) => appended[i]?.id === w.id));
      const like = appended.map((w) => [w.width_mm, w.height_mm, w.arrange.kind.type, w.arrange.gap_mm].join());
      check("Settings' new walls: a new exhibition's two and the one added are like them", like.length === 3 && like.every((w) => w === "4000,2800,even,120"), like);
      check("the walls there were stay as they are", kept === JSON.stringify((await lay()).walls.walls.map((w) => [w.width_mm, w.height_mm, w.arrange])));
      await newWalls("500", "300", "row", "8");
      settingsMoved = false;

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
        for (let i = 0; i < 12; i++) walls.push({ action: "add_wall", before: null, name: "Wall " + (i + 3), like: { width_mm: 20000, height_mm: 3000, arrange: { kind: { type: "row" }, align: "centre", gap_mm: 80 } } });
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
      if (settingsMoved) await (async () => (await d.key("Escape"), newWalls("500", "300", "row", "8")))().catch(() => {});
      if (libMade) await inv("library_remove_frame", { id: libMade }).catch(() => {});
      await d.evaluate(`localStorage.removeItem("walls-fit-marks")`).catch(() => {});
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(`${ROOM}; ${keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`}`).catch(() => {});
      // The projects made are gone: the window leaves them (the Photos tab), so nothing is
      // left showing one.
      await d.evaluate(`[...document.querySelectorAll("nav.tabs button")].find((b) => b.innerText.trim() === "Photos")?.click()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
