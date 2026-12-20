// The pool's bigger photos: makes a project ("Pool try-out", 14 photos in its pool, 4 of them
// in the sequence), sets the photos per row by keys, Ctrl+wheel and the number (the
// sequence's tiles keep their size), drags the pool's edge, opens a pool photo in the viewer
// with Enter and a double click, steps and comes back to the tile, adds a photo with
// Ctrl+Enter, and steps within *unused only*. Real mouse and key input on the page. Only the
// test instance's library is written; the project is left for a look, and made afresh by
// the next run.
// Expected: every step ok, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/pool.mjs --port 9241
// (POOL_SHOT=<file.png> takes a screenshot at the end)
const NAME = "Pool try-out";
const TILES = `[...document.querySelectorAll(".projects .board [data-slot]")].length`;
const COLS = `getComputedStyle(document.querySelector(".pool .items")).gridTemplateColumns.split(" ").length`;
const WIDTH = `Math.round(document.querySelector(".pool").getBoundingClientRect().width)`;
const SEQ_TILE = `Math.round(document.querySelector(".projects .board [data-slot]").getBoundingClientRect().width)`;
const FOCUS = `document.querySelector(".pool .item.focus")?.dataset.key ?? null`;
const VIEWER = `!!document.querySelector(".viewer")`;
const BOX = (selector, k = 0) => `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, top: r.top, w: r.width }; })()`;

export default {
  name: "check-pool",
  title: "The pool's bigger photos",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok });
      console.log(JSON.stringify({ step, ok, got }));
    };
    const keys = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      for (const p of await inv("project_list")) if (p.meta.name === ${JSON.stringify(NAME)}) await inv("project_delete", { id: p.id });
      const rows = (await inv("query", { filter: {}, options: { limit: 14, sort: "Date" } })).rows;
      const p = await inv("project_create", { name: ${JSON.stringify(NAME)} });
      await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
      const doc = (await inv("project_doc", { version: p.current })).doc;
      const keys = doc.pool.map((e) => e.photo.key);
      const slots = keys.slice(0, 4).map((k) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [k], chosen: k }, note: "" }));
      await inv("project_edit", { version: p.current, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }], label: "Lay out", coalesce: null });
      localStorage.setItem("project", p.id);
      localStorage.setItem("project-tab:" + p.id, "story");
      for (const k of ["project-pool-cols", "project-pool-width", "project-pool-off"]) localStorage.removeItem(k);
      return keys;
    })()`);
    await d.evaluate(`location.reload()`);
    await d.sleep(1500);
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.press(".tabs button", /^Projects$/);
    await d.waitFor(".pool [data-key]");
    await d.settle();

    check("the pool starts 268 px wide, three photos per row", (await d.evaluate(COLS)) === 3 && (await d.evaluate(WIDTH)) === 268, { cols: await d.evaluate(COLS), width: await d.evaluate(WIDTH) });

    // Photos per row, by the keys, with focus in the pool: the sequence's tiles stay.
    const seq = await d.evaluate(SEQ_TILE);
    const first = await d.evaluate(BOX(".pool [data-key]", 4));
    await d.clickAt(first.x, first.y);
    await d.key("+", { modifiers: 2 });
    check("Ctrl+plus in the pool: two per row, the sequence's tiles as they were", (await d.evaluate(COLS)) === 2 && (await d.evaluate(SEQ_TILE)) === seq, { cols: await d.evaluate(COLS), seq, now: await d.evaluate(SEQ_TILE) });
    await d.key("0", { modifiers: 2 });
    check("Ctrl+0: three again", (await d.evaluate(COLS)) === 3, await d.evaluate(COLS));
    await d.key("-", { modifiers: 2 });
    await d.key("-", { modifiers: 2 });
    await d.key("-", { modifiers: 2 });
    check("Ctrl+minus stops at five per row", (await d.evaluate(COLS)) === 5, await d.evaluate(COLS));
    const at = await d.evaluate(BOX(".pool .items"));
    await d.wheel(at.x, at.y, -600, { steps: 6, modifiers: 2 });
    check("Ctrl+wheel up over the pool: one per row, the sequence's tiles as they were", (await d.evaluate(COLS)) === 1 && (await d.evaluate(SEQ_TILE)) === seq, { cols: await d.evaluate(COLS), now: await d.evaluate(SEQ_TILE) });
    await d.evaluate(`(() => { const i = document.querySelector(".pool .per input[type=number]"); i.value = "2"; i.dispatchEvent(new Event("change", { bubbles: true })); })()`);
    await d.sleep(200);
    check("the number sets two per row, and it is kept", (await d.evaluate(COLS)) === 2 && (await d.evaluate(`localStorage.getItem("project-pool-cols")`)) === "2", await d.evaluate(COLS));

    // As the header's tile size: − and + side by side around the slider, the count after them.
    const order = await d.evaluate(`[...document.querySelector(".pool .per").children].map((e) => e.getAttribute("aria-label") ?? e.tagName.toLowerCase()).join(" | ")`);
    check("the controls read − | slider | + | count, as in the header", order === "Smaller photos | Photo size | Bigger photos | label", order);
    await d.click(".pool .per button[aria-label='Bigger photos']");
    await d.sleep(200);
    const slider = () => d.evaluate(`+document.querySelector(".pool .per input[type=range]").value`);
    check("+ gives bigger photos: one per row, the slider at its right end", (await d.evaluate(COLS)) === 1 && (await slider()) === 5, { cols: await d.evaluate(COLS), slider: await slider() });
    await d.click(".pool .per button[aria-label='Smaller photos']");
    await d.sleep(200);
    check("− gives smaller photos: two per row, the slider one step left", (await d.evaluate(COLS)) === 2 && (await slider()) === 4, { cols: await d.evaluate(COLS), slider: await slider() });
    await d.evaluate(`(() => { const r = document.querySelector(".pool .per input[type=range]"); r.value = "1"; r.dispatchEvent(new Event("input", { bubbles: true })); })()`);
    await d.sleep(200);
    check("the slider at its left end: five per row, the number says 5", (await d.evaluate(COLS)) === 5 && (await d.evaluate(`document.querySelector(".pool .per input[type=number]").value`)) === "5", await d.evaluate(COLS));
    await d.click(".pool .per button[aria-label='Smaller photos']");
    await d.sleep(200);
    const kept = await d.evaluate(`document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.tagName`);
    check("− at five per row is dimmed, does nothing, and keeps the focus", (await d.evaluate(COLS)) === 5 && kept === "Smaller photos" && (await d.evaluate(`document.querySelector(".pool .per button[aria-label='Smaller photos']").getAttribute("aria-disabled")`)) === "true", { cols: await d.evaluate(COLS), kept });
    await d.key("+", { modifiers: 2 });
    check("so Ctrl+plus right after still sizes the pool: four per row", (await d.evaluate(COLS)) === 4, await d.evaluate(COLS));
    await d.evaluate(`(() => { const i = document.querySelector(".pool .per input[type=number]"); i.value = "2"; i.dispatchEvent(new Event("change", { bubbles: true })); })()`);
    await d.sleep(200);

    // The edge, dragged left: wider, kept; photos bigger.
    const edge = await d.evaluate(BOX(".pool .edge"));
    const tileBefore = (await d.evaluate(BOX(".pool [data-key]"))).w;
    await d.drag(edge.x, 300, edge.x - 300, 300);
    await d.sleep(300);
    const wide = await d.evaluate(WIDTH);
    // The sequence keeps 360 px: a small window stops the pool short.
    const pane = await d.evaluate(`document.querySelector(".pool").parentElement.clientWidth`);
    const tileAfter = (await d.evaluate(BOX(".pool [data-key]"))).w;
    check("dragging the edge left by 300 px widens the pool by as much (the sequence keeps 360 px), and it is kept", Math.abs(wide - Math.min(568, pane - 360)) <= 2 && (await d.evaluate(`localStorage.getItem("project-pool-width")`)) === String(wide) && tileAfter > tileBefore + 100, { wide, pane, tileBefore, tileAfter });
    check("tiles this small keep the thumbnail", (await d.evaluate(`document.querySelectorAll(".pool img.sharp").length`)) === 0, tileAfter);

    // One per row in a pool as wide as it gets, the sidebar and the details out of the way:
    // tiles over 560 device px, which take the preview.
    await d.press("button", /^Sidebar$/);
    await d.press("button", /^Details$/);
    await d.key("+", { modifiers: 2 });
    const far = await d.evaluate(BOX(".pool .edge"));
    await d.drag(far.x, 300, far.x - 700, 300);
    await d.sleep(1200);
    const big = (await d.evaluate(BOX(".pool [data-key]"))).w * (await d.evaluate(`devicePixelRatio`));
    const sharp = await d.evaluate(`document.querySelectorAll(".pool img.sharp").length`);
    check("one per row in a wide pool: tiles over 560 device px, with the preview over the thumbnail", big > 560 && sharp > 0, { big, sharp, width: await d.evaluate(WIDTH) });
    await d.evaluate(`document.querySelector(".pool .edge").focus()`);
    await d.key("Home");
    await d.sleep(300);
    check("Home on the edge: 268 px again, and no previews", (await d.evaluate(WIDTH)) === 268 && (await d.evaluate(`document.querySelectorAll(".pool img.sharp").length`)) === 0, await d.evaluate(WIDTH));
    await d.press("button", /^Sidebar$/);
    await d.press("button", /^Details$/);
    await d.evaluate(`(() => { const i = document.querySelector(".pool .per input[type=number]"); i.value = "2"; i.dispatchEvent(new Event("change", { bubbles: true })); })()`);
    await d.sleep(300);

    // The viewer: Enter, the arrows, Esc back to the tile reached.
    const t5 = await d.evaluate(BOX(".pool [data-key]", 5));
    await d.clickAt(t5.x, t5.y);
    const tilesBefore = await d.evaluate(TILES);
    await d.key("Enter");
    await d.sleep(400);
    check("Enter on a pool photo opens the viewer, and adds nothing", (await d.evaluate(VIEWER)) && (await d.evaluate(TILES)) === tilesBefore, { viewer: await d.evaluate(VIEWER) });
    await d.key("ArrowRight");
    await d.sleep(300);
    check("→ in the viewer steps to the pool's next photo", (await d.evaluate(FOCUS)) === keys[6] && (await d.evaluate(VIEWER)), await d.evaluate(FOCUS));
    await d.key("Escape");
    await d.sleep(400);
    check("Esc closes it, with the keys back on that photo's tile", !(await d.evaluate(VIEWER)) && (await d.evaluate(`document.activeElement?.dataset?.key ?? null`)) === keys[6], await d.evaluate(`document.activeElement?.dataset?.key ?? null`));
    await d.key("ArrowDown");
    check("↓ moves a row down: two photos on", (await d.evaluate(FOCUS)) === keys[8], await d.evaluate(FOCUS));

    const t7 = await d.evaluate(BOX(".pool [data-key]", 7));
    await d.clickAt(t7.x, t7.y);
    await d.clickAt(t7.x, t7.y, { clickCount: 2 });
    await d.sleep(400);
    check("a double click opens the viewer, and adds nothing", (await d.evaluate(VIEWER)) && (await d.evaluate(TILES)) === tilesBefore, { tiles: await d.evaluate(TILES) });
    await d.key("Escape");
    await d.sleep(300);

    await d.rightClick(".pool .item.focus");
    await d.click(".menu[role=menu] button", "Open in the viewer");
    await d.sleep(400);
    check("the menu's Open in the viewer opens it", await d.evaluate(VIEWER), null);
    await d.key("Escape");
    await d.sleep(300);

    await d.key("Enter", { modifiers: 2 });
    await d.sleep(400);
    check("Ctrl+Enter adds the photo to the sequence", (await d.evaluate(TILES)) === tilesBefore + 1 && !(await d.evaluate(VIEWER)), { tiles: await d.evaluate(TILES) });

    // Unused only: the viewer steps through the photos shown.
    await d.press(".pool .unused input");
    await d.sleep(300);
    const shown = await d.evaluate(`[...document.querySelectorAll(".pool [data-key]")].map((t) => t.dataset.key)`);
    const u0 = await d.evaluate(BOX(".pool [data-key]", 0));
    await d.clickAt(u0.x, u0.y);
    await d.key("Enter");
    await d.sleep(300);
    for (let i = 0; i < shown.length + 2; i++) await d.key("ArrowRight");
    await d.sleep(300);
    check("with unused only, the viewer stops at the last photo shown", (await d.evaluate(FOCUS)) === shown.at(-1) && shown.length === 9, { focus: await d.evaluate(FOCUS), shown: shown.length });
    await d.key("Escape");
    await d.press(".pool .unused input");
    await d.sleep(300);

    const shot = process.env.POOL_SHOT;
    if (shot) await d.shot(shot);
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
