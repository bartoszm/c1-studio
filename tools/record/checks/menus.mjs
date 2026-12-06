// P0 of Projects (shared Menu, lib/selection, Compare's gesture math in lib/compare): a
// sidebar section's menu and a photo's menu open inside the window and close on a click
// outside; click, Ctrl-click and Shift-click pick tiles as before; in Compare the wheel
// zooms and a drag pans. Real mouse and key input; nothing is written.
// Expected: every step ok, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/menus.mjs --port 9237
const MENU = `(() => {
  const m = document.querySelector(".menu[role=menu]");
  if (!m) return null;
  const r = m.getBoundingClientRect();
  return { title: m.querySelector(".menu-title")?.innerText ?? "", inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, shield: !!document.querySelector(".menu-shield"), photo: m.classList.contains("photo-menu") };
})()`;
const CELL = (k) => `(() => { const c = document.querySelectorAll(".cell")[${k}]; if (!c) return null; const r = c.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;
const LAST = `(() => { const m = document.querySelector("main").getBoundingClientRect(); const cs = [...document.querySelectorAll(".cell")].filter((c) => { const r = c.getBoundingClientRect(); return r.bottom <= m.bottom && r.right <= m.right; }); const r = cs.at(-1)?.getBoundingClientRect(); return r ? { x: r.right - 4, y: r.bottom - 4 } : null; })()`;
const PICKED = `document.querySelectorAll(".cell.picked").length`;
// One photo is focused (`.sel`), not marked picked: the grid marks picks from two on.
const ONE = `document.querySelectorAll(".cell.picked").length === 0 && document.querySelectorAll(".cell.sel").length === 1`;

export default {
  name: "check-menus",
  title: "Menus and picking",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    await d.settle();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok });
      console.log(JSON.stringify({ step, ok, got }));
    };
    const outside = async () => { await d.clickAt(6, 300); await d.sleep(400); };

    await d.rightClick("button.head", /Albums/i);
    await d.sleep(400);
    let m = await d.evaluate(MENU);
    check("a section's menu opens with its title, inside the window", !!m && /albums/i.test(m.title) && m.inside && m.shield, m);
    await outside();
    check("a click outside closes it", !(await d.evaluate(MENU)), null);

    const last = await d.evaluate(LAST);
    await d.move(last.x, last.y);
    await d.sleep(80);
    await d.evaluate(`(() => { const e = document.elementFromPoint(${last.x}, ${last.y}); e.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: ${last.x}, clientY: ${last.y}, button: 2 })); })()`);
    await d.sleep(600);
    m = await d.evaluate(MENU);
    check("a photo's menu at the window's corner is moved inside it", !!m && m.photo && m.inside, m);
    await outside();
    check("and closes on a click outside", !(await d.evaluate(MENU)), null);

    const at = async (k) => d.evaluate(CELL(k));
    let p = await at(0);
    await d.clickAt(p.x, p.y);
    await d.sleep(300);
    check("a click focuses one tile", await d.evaluate(ONE), await d.evaluate(PICKED));
    p = await at(3);
    await d.clickAt(p.x, p.y, { modifiers: 8 });
    await d.sleep(400);
    check("Shift-click picks the range", (await d.evaluate(PICKED)) === 4, await d.evaluate(PICKED));
    p = await at(1);
    await d.clickAt(p.x, p.y, { modifiers: 2 });
    await d.sleep(300);
    check("Ctrl-click takes one out", (await d.evaluate(PICKED)) === 3, await d.evaluate(PICKED));
    p = await at(5);
    await d.clickAt(p.x, p.y, { modifiers: 2 });
    await d.sleep(300);
    check("Ctrl-click adds one", (await d.evaluate(PICKED)) === 4, await d.evaluate(PICKED));
    p = await at(2);
    await d.clickAt(p.x, p.y);
    await d.sleep(300);
    check("a plain click leaves one again", await d.evaluate(ONE), await d.evaluate(PICKED));

    // Compare's zoom and pan (its gesture math is shared with lib/panzoom now).
    p = await at(3);
    await d.clickAt(p.x, p.y, { modifiers: 2 });
    await d.sleep(300);
    await d.key("c");
    await d.waitFor("[data-pane='0'] .zoom");
    await d.sleep(600);
    const ZOOM = `document.querySelector("[data-pane='0'] .zoom").getAttribute("style") ?? ""`;
    const PANE = `(() => { const r = document.querySelector("[data-pane='0']").getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;
    const before = await d.evaluate(ZOOM);
    const c = await d.evaluate(PANE);
    await d.wheel(c.x, c.y, -400);
    await d.sleep(400);
    const zoomed = await d.evaluate(ZOOM);
    check("the wheel zooms a pane in", zoomed !== before && /scale\((?!1\))/.test(zoomed), { before, zoomed });
    await d.drag(c.x, c.y, c.x + 80, c.y + 40);
    await d.sleep(400);
    const panned = await d.evaluate(ZOOM);
    check("a drag pans it", panned !== zoomed, { zoomed, panned });
    await d.key("Escape");
    await d.sleep(400);
    check("Esc closes Compare", !(await d.evaluate(`!!document.querySelector("[data-pane]")`)), null);

    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
