// P1b of Projects: the Projects tab. Makes a project, adds grid photos to it by the photo
// menu and by a drag, moves tiles by drag (one, then two together) and by Alt+→, stacks
// two with `s` and switches with `]`, undoes and redoes, presses Enter and Delete on a
// tile's counter button (the button's, not the board's), leaves *Move to position…* empty
// (nothing moves), copies the version, adds a photo to every version's pool and finds it in
// both, makes a pool photo an alternate with Shift+Enter, takes a photo that is in use out of the
// pools (kept, and said so), drops 5 → 3 in the gap and on an edge, passes a tile's middle quickly
// (inserts) and holds still on it or holds Alt (stacks), hides the sidebar (Ctrl+B), the photo
// strip, the pool and all three (f, Esc), sizes the tiles by keys and Ctrl+wheel, hides and
// brings back the strip (Ctrl+J, its ⌄, its bar by a click and a drag) and the pool
// (Ctrl+Alt+B), sees no Pairs in the Story tab, makes a book with + Book and works its
// story strip (a tile shows its spread; a drag moves in the story, Alt+drag in this book;
// Ctrl+Z undoes them in turn; Ctrl+→ and Ctrl+Shift+→; Delete leaves out, the bar's chip
// restores), sets Pairs to one photo per spread in Book settings, duplicates the book from
// its tab, and times the storyboard and a book tab's strip of a 500-slot version. Real mouse
// and key input on the page; the 500 slots are made through the app's own calls. Only the
// test instance's library is written; the projects made are deleted at the end.
// Expected: every step ok, the timings, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/projects.mjs --port 9239
const TILES = `[...document.querySelectorAll(".projects .board [data-slot]")].map((t) => t.dataset.slot)`;
const POOL = `[...document.querySelectorAll(".projects .pool [data-key]")].map((t) => t.dataset.key)`;
const SAID = `document.querySelector(".projects .said")?.innerText ?? ""`;
const BOX = (selector, k = 0) => `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom }; })()`;
const TILE = (k) => BOX(".projects .board [data-slot]", k);
const CELL = (k) => BOX(".cell", k);
const invoke = (cmd, args) => `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`;

export default {
  name: "check-projects",
  title: "The Projects tab",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    await d.settle();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok });
      console.log(JSON.stringify({ step, ok, got }));
    };
    const tiles = () => d.evaluate(TILES);
    const pool = () => d.evaluate(POOL);
    const menuItem = async (text) => {
      await d.waitFor(".menu[role=menu] button", text);
      // The menu is placed to fit the window once shown: click where it ends up.
      await d.sleep(300);
      await d.click(".menu[role=menu] button", text);
      await d.sleep(300);
    };
    /** Answers the question asked: types `value` (when given) and presses Enter. */
    const answer = async (value) => {
      await d.waitFor(".confirm", null);
      if (value !== undefined) {
        await d.key("a", { modifiers: 2 });
        await d.type(value, 10);
      }
      await d.key("Enter");
      await d.sleep(600);
    };
    const made = [];
    /** The versions' cards (the version button), a new version from them, or one opened. */
    const versionCards = async () => {
      await d.click(".projects .bar .pick.version");
      await d.waitFor(".pop[role=dialog] .vmain", null);
      await d.sleep(300);
    };
    const newVersion = async () => {
      await versionCards();
      await d.click(".pop .foot button", "+ New version");
      await answer();
    };
    const openVersionCard = async (version) => {
      await versionCards();
      await d.evaluate(`[...document.querySelectorAll(".pop .vmain")].find((b) => b.querySelector(".vn b")?.innerText === ${JSON.stringify(version)})?.click()`);
      await d.sleep(800);
    };
    const name = `Check ${new Date().toISOString().slice(0, 19).replace("T", " ")}`;

    // A project, its storyboard as tiles in chapters (not pairs).
    const ROOM = `["project-pairs", "side-off", "project-strip-off", "project-pool-off"].forEach((k) => localStorage.removeItem(k))`;
    await d.evaluate(ROOM);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    // Small tiles: a chapter of seven is one row, all on screen however short the board.
    const keptTiles = await d.evaluate(`localStorage.getItem("project-tiles")`);
    await d.evaluate(`localStorage.setItem("project-tiles", "64")`);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick", "Project");
    // The photo strip at its usual height (Home on the splitter), so the tab has room.
    const keptStrip = await d.evaluate(`localStorage.getItem("strip")`);
    await d.evaluate(`document.querySelector(".splitter").focus()`);
    await d.key("Home");
    await d.click(".projects .bar .pick", "Project");
    await menuItem("New project…");
    await answer(name);
    await d.waitFor(".projects .bar .pick b", name);
    const project = await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_list").then((l) => l.find((p) => p.meta.name === ${JSON.stringify(name)}))`);
    if (project) made.push(project.id);
    check("a project is made and opened", !!project && (await tiles()).length === 0, project?.meta.name);

    // Photos from the grid: six through the photo menu, one by a drag.
    let p = await d.evaluate(CELL(0));
    await d.clickAt(p.x, p.y);
    p = await d.evaluate(CELL(5));
    await d.clickAt(p.x, p.y, { modifiers: 8 });
    await d.sleep(300);
    await d.rightClick(".cell.picked");
    await menuItem("Add to project…");
    await d.waitFor(".dialog button.primary", "Add");
    await d.click(".dialog button.primary", "Add");
    await d.waitFor(null, null, { fn: `${TILES}.length === 6` }).catch(() => {});
    check("six photos added from the photo menu, to the pool and the sequence", (await tiles()).length === 6 && (await pool()).length === 6, { tiles: (await tiles()).length, pool: (await pool()).length });

    p = await d.evaluate(CELL(6));
    await d.clickAt(p.x, p.y);
    const end = await d.evaluate(BOX(".projects [data-end]"));
    await d.dragDrop(p.x, p.y, end.x, end.y);
    await d.waitFor(null, null, { fn: `${TILES}.length === 7`, timeout: 5000 }).catch(() => {});
    check("a photo dragged from the grid lands at the chapter's end", (await tiles()).length === 7, (await tiles()).length);

    // Reorder by drag: the first tile to after the third.
    let before = await tiles();
    let a = await d.evaluate(TILE(0));
    let b = await d.evaluate(TILE(2));
    await d.dragDrop(a.x, a.y, b.right - 3, b.y);
    await d.sleep(800);
    let after = await tiles();
    check("a tile dragged to another's right edge goes after it", after.slice(0, 3).join() === [before[1], before[2], before[0]].join(), { before: before.slice(0, 4), after: after.slice(0, 4) });
    check("the move is said", /^Moved 01 → after/.test(await d.evaluate(SAID)), await d.evaluate(SAID));

    // Alt+→ moves the focused tile one place on.
    before = after;
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.sleep(200);
    await d.key("ArrowRight", { modifiers: 1 });
    await d.sleep(800);
    after = await tiles();
    check("Alt+→ moves the focused tile one place on", after[1] === before[0] && after[0] === before[1], { before: before.slice(0, 3), after: after.slice(0, 3) });

    // Two tiles dragged together keep their order.
    before = after;
    a = await d.evaluate(TILE(1));
    await d.clickAt(a.x, a.y);
    b = await d.evaluate(TILE(3));
    await d.clickAt(b.x, b.y, { modifiers: 2 });
    await d.sleep(200);
    const target = await d.evaluate(TILE(6));
    a = await d.evaluate(TILE(1));
    await d.dragDrop(a.x, a.y, target.left + 3, target.y);
    await d.sleep(800);
    after = await tiles();
    const expected = [before[0], before[2], before[4], before[5], before[1], before[3], before[6]];
    check("two picked tiles dragged together keep their order", after.join() === expected.join(), { before, after });

    // Stack two with s, switch with ].
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    b = await d.evaluate(TILE(1));
    await d.clickAt(b.x, b.y, { modifiers: 8 });
    await d.sleep(200);
    await d.key("s");
    await d.sleep(800);
    const count = () => d.evaluate(`document.querySelector(".projects .board [data-slot] .count")?.innerText ?? ""`);
    check("s stacks the two picked slots into one", (await tiles()).length === 6 && (await count()) === "1/2", { tiles: (await tiles()).length, count: await count() });
    await d.key("]");
    await d.sleep(700);
    check("] shows the other photo of the stack", (await count()) === "2/2", await count());

    // Undo, redo.
    await d.key("z", { modifiers: 2 });
    await d.sleep(700);
    const undone = await count();
    await d.key("y", { modifiers: 2 });
    await d.sleep(700);
    check("Ctrl+Z takes the choice back, Ctrl+Y makes it again", undone === "1/2" && (await count()) === "2/2", { undone, redone: await count() });

    // Keys on a button inside the board are the button's: Tab from the stacked tile to its
    // counter, Enter opens the strip (not the viewer), Delete takes nothing out.
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.sleep(200);
    await d.key("Tab");
    const onCount = await d.evaluate(`document.activeElement?.classList.contains("count") ?? false`);
    await d.key("Enter");
    await d.sleep(400);
    const strip = await d.evaluate(`!!document.querySelector(".projects .alts")`);
    const viewer = await d.evaluate(`!!document.querySelector(".viewer")`);
    before = await tiles();
    await d.key("Delete");
    await d.sleep(600);
    const kept = (await tiles()).length === before.length;
    await d.key("Enter");
    await d.sleep(300);
    check("Enter on a tile's counter opens its strip, Delete there takes nothing out", onCount && strip && !viewer && kept, { onCount, strip, viewer, kept });

    // Move to position… with nothing typed moves nothing.
    before = await tiles();
    await d.rightClick(".projects .board [data-slot]:nth-child(2)");
    await menuItem("Move to position…");
    await d.waitFor(".confirm input");
    await d.key("a", { modifiers: 2 });
    await d.key("Backspace");
    await d.key("Enter");
    await d.sleep(700);
    after = await tiles();
    check("Move to position… with an empty field moves nothing", after.join() === before.join() && /No position/.test(await d.evaluate(SAID)), await d.evaluate(SAID));

    // A copy of the version.
    const original = await d.evaluate(`document.querySelector(".projects .bar .pick.version b")?.innerText`);
    await newVersion();
    await d.waitFor(".projects .bar .pick", "(copy)");
    check("New version (copy) makes and opens the copy, the same sequence", (await tiles()).length === 6, { from: original, tiles: (await tiles()).length });

    // A photo added in the copy, for every version, is in both pools.
    const poolBefore = await pool();
    p = await d.evaluate(CELL(10));
    await d.clickAt(p.x, p.y);
    await d.rightClick(".cell.sel");
    await menuItem("Add to project…");
    await d.waitFor(".dialog button.primary", "Add");
    const scopeAll = await d.evaluate(`document.querySelector(".dialog input[type=radio][value=all]")?.checked ?? false`);
    await d.click(".dialog button.primary", "Add");
    await d.sleep(1200);
    const copyPool = await pool();
    const added = copyPool.find((k) => !poolBefore.includes(k));
    await openVersionCard("Version 1");
    const firstPool = await pool();
    check("a photo added for every version is in both pools", scopeAll && !!added && firstPool.includes(added), { scopeAll, added, copy: copyPool.length, first: firstPool.length });

    // The drop on a tile's middle without the mouse: a pool photo, Shift+Enter, becomes an
    // alternate of the focused slot.
    a = await d.evaluate(TILE(1));
    await d.clickAt(a.x, a.y);
    await d.sleep(200);
    const item = await d.evaluate(BOX(`.projects .pool [data-key="${added}"]`));
    await d.clickAt(item.x, item.y);
    await d.sleep(200);
    await d.key("Enter", { modifiers: 8 });
    await d.sleep(800);
    const second = await d.evaluate(`document.querySelectorAll(".projects .board [data-slot]")[1]?.querySelector(".count")?.innerText ?? ""`);
    const marked = await d.evaluate(`!!document.querySelector('.projects .pool [data-key="${added}"] .use.alternate')`);
    check("Shift+Enter on a pool photo adds it as an alternate of the focused slot", second === "1/2" && marked, { second, marked, said: await d.evaluate(SAID) });

    // Taking a photo out of the pools where the sequence uses it: kept, and said so.
    const used = await d.evaluate(`[...document.querySelectorAll(".projects .pool [data-key]")].findIndex((e) => e.querySelector(".use.chosen"))`);
    const usedKey = firstPool[used];
    await d.rightClick(`.projects .pool [data-key="${usedKey}"]`);
    await menuItem("Remove from the pool…");
    await d.waitFor(".confirm", null);
    await d.click(".confirm .buttons .primary", "Remove");
    await d.sleep(1200);
    const told = await d.evaluate(SAID);
    check("a photo in use stays in the pool, and where is said", (await pool()).includes(usedKey) && /kept in .*Version 1.*sequences? uses? it/.test(told), told);

    // Drops land between tiles: in the gap, on an edge, across a middle passed quickly; only
    // a hold (or Alt) on a photo's middle stacks. 5 → 3 is the fifth tile put third.
    const moveTo = (list, from, to) => {
      const l = list.filter((_, k) => k !== from);
      l.splice(to, 0, list[from]);
      return l;
    };
    /** How many photos a slot holds: its counter's “1/3”, else 1. */
    const held = (id) => d.evaluate(`Number((document.querySelector('.projects .board [data-slot="${id}"] .count')?.innerText ?? "1/1").split("/")[1])`);
    before = await tiles();
    a = await d.evaluate(TILE(4));
    b = await d.evaluate(TILE(1));
    let c = await d.evaluate(TILE(2));
    await d.dragDrop(a.x, a.y, (b.right + c.left) / 2, c.y);
    await d.sleep(800);
    after = await tiles();
    check("5 → 3 dropped in the gap between two tiles", Math.abs(b.y - c.y) < 2 && after.join() === moveTo(before, 4, 2).join(), { before, after });
    before = after;
    a = await d.evaluate(TILE(4));
    c = await d.evaluate(TILE(2));
    await d.dragDrop(a.x, a.y, c.left + 3, c.y);
    await d.sleep(800);
    after = await tiles();
    check("5 → 3 dropped on the third tile's left edge", after.join() === moveTo(before, 4, 2).join(), { before, after });
    before = after;
    a = await d.evaluate(TILE(4));
    c = await d.evaluate(TILE(1));
    const stackedBefore = await held(before[1]);
    await d.dragDrop(a.x, a.y, c.x - 4, c.y);
    await d.sleep(800);
    after = await tiles();
    check("a quick drop on a tile's middle inserts, it does not stack", after.length === before.length && after.join() === moveTo(before, 4, 1).join() && (await held(before[1])) === stackedBefore, { before, after });
    before = after;
    a = await d.evaluate(TILE(4));
    c = await d.evaluate(TILE(2));
    const onto = before[2];
    const ontoHeld = await held(onto);
    await d.dragDrop(a.x, a.y, c.x, c.y, { hold: 900 });
    await d.sleep(800);
    after = await tiles();
    check("held still on a tile's middle, the drop stacks onto it", after.length === before.length - 1 && !after.includes(before[4]) && (await held(onto)) === ontoHeld + 1, { before, after, held: await held(onto) });
    before = after;
    a = await d.evaluate(TILE(3));
    c = await d.evaluate(TILE(0));
    const altOnto = before[0];
    const altHeld = await held(altOnto);
    await d.dragDrop(a.x, a.y, c.x, c.y, { modifiers: 1 });
    await d.sleep(800);
    after = await tiles();
    check("with Alt held, a drop on a tile's middle stacks at once", after.length === before.length - 1 && (await held(altOnto)) === altHeld + 1, { before, after });

    // Room: the sidebar (Ctrl+B), the photo strip, the pool folded, focus (f, Esc), zoom.
    const shownEl = (selector) => d.evaluate(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); return !!e && e.getClientRects().length > 0; })()`);
    const tileSize = () => d.evaluate(`parseInt(getComputedStyle(document.querySelector(".projects .board")).getPropertyValue("--ts"))`);
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.sleep(200);
    await d.key("b", { modifiers: 2 });
    await d.sleep(300);
    const sideHidden = !(await shownEl(".app > aside")) && (await d.evaluate(`localStorage.getItem("side-off")`)) === "1";
    await d.click("header button[aria-label=Sidebar]");
    await d.sleep(300);
    check("Ctrl+B hides the sidebar (kept), its button shows it again", sideHidden && (await shownEl(".app > aside")), { sideHidden, shown: await shownEl(".app > aside") });
    await d.click(".projects .room button", "Browse library");
    await d.sleep(300);
    const stripHidden = !(await shownEl(".pane > main"));
    await d.click(".projects .room button", "Browse library");
    await d.sleep(300);
    check("Photo strip hides the grid under the sequence and shows it again", stripHidden && (await shownEl(".pane > main")), { stripHidden });
    await d.click(".projects .pool .fold");
    await d.sleep(300);
    const rail = await d.evaluate(`document.querySelector(".projects .rail")?.innerText.replace(/\\s+/g, " ") ?? ""`);
    const folded = !(await shownEl(".projects .pool"));
    await d.click(".projects .rail");
    await d.sleep(300);
    const back = await shownEl(".projects .pool");
    check("» folds the pool to a rail with its count, the rail brings it back", folded && back && /Pool/.test(rail) && rail.includes(String((await pool()).length)), { folded, rail, back });
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.sleep(200);
    await d.key("f");
    await d.sleep(400);
    const focusOn = { side: await shownEl(".app > aside"), strip: await shownEl(".pane > main"), pool: await shownEl(".projects .pool"), rail: await shownEl(".projects .rail") };
    await d.key("Escape");
    await d.sleep(400);
    const focusOff = { side: await shownEl(".app > aside"), strip: await shownEl(".pane > main"), pool: await shownEl(".projects .pool") };
    await d.key("f");
    await d.sleep(300);
    await d.key("f");
    await d.sleep(300);
    const again = await shownEl(".projects .pool");
    check("f hides the sidebar, the strip and the pool; Esc and f bring them back", !focusOn.side && !focusOn.strip && !focusOn.pool && !focusOn.rail && focusOff.side && focusOff.strip && focusOff.pool && again, { focusOn, focusOff, again });
    await d.key("f");
    await d.key("b", { modifiers: 3 });
    await d.sleep(300);
    const shownFromFocus = { pool: await shownEl(".projects .pool"), focused: await d.evaluate(`[...document.querySelectorAll(".projects .room button")].find(b => b.textContent.trim() === "Focus")?.getAttribute("aria-pressed")`) };
    check("Ctrl+Alt+B exits Focus and opens the pool", shownFromFocus.pool && shownFromFocus.focused === "false", shownFromFocus);
    const size0 = await tileSize();
    await d.key("=", { modifiers: 2 });
    await d.sleep(200);
    const bigger = await tileSize();
    await d.key("-", { modifiers: 2 });
    await d.key("-", { modifiers: 2 });
    await d.sleep(200);
    const smaller = await tileSize();
    const seq = await d.evaluate(BOX(".projects .seq"));
    await d.wheel(seq.x, seq.y, -120, { steps: 1, modifiers: 2 });
    await d.sleep(200);
    const wheeled = await tileSize();
    await d.key("0", { modifiers: 2 });
    await d.sleep(200);
    const fitted = await tileSize();
    const slider = await d.evaluate(`document.querySelector(".projects .bar input[type=range]")?.value`);
    check("Ctrl+plus, Ctrl+minus, Ctrl+wheel and Ctrl+0 size the tiles; the slider follows", bigger > size0 && smaller < bigger && wheeled > smaller && fitted > 0 && String(fitted) === slider, { size0, bigger, smaller, wheeled, fitted, slider });

    // Zoomed all the way in (in focus, the board at its biggest): one tile as big as the
    // board, the slider at its end, and the tile sharp from the preview.
    await d.key("f");
    await d.sleep(300);
    let presses = 0;
    for (let was = -1; presses < 40 && was !== (await tileSize()); presses++) {
      was = await tileSize();
      await d.key("=", { modifiers: 2 });
      await d.sleep(60);
    }
    const sharpOf = `(() => { const t = document.querySelector(".projects .board .tile.photo"); const s = t?.querySelector("img.sharp"); return { src: s?.getAttribute("src") ?? null, ready: !!s?.classList.contains("ready") }; })()`;
    let sharp = null;
    for (let i = 0; i < 40; i++) {
      await d.sleep(150);
      sharp = await d.evaluate(sharpOf);
      if (sharp.ready) break;
    }
    const zoomed = await d.evaluate(`(() => { const b = document.querySelector(".projects .board").getBoundingClientRect(); const t = document.querySelector(".projects .board .tile.photo").getBoundingClientRect(); const r = document.querySelector(".projects .bar input[type=range]"); return { boardH: Math.round(b.height), boardW: Math.round(b.width), tileH: Math.round(t.height), tileW: Math.round(t.width), max: r?.max, value: r?.value, dpr: devicePixelRatio }; })()`);
    const most = await tileSize();

    check("Ctrl+plus up to the end: a tile at least 60% of the board's height, the slider at its end, the preview over the thumbnail", most > 240 && zoomed.tileH >= 0.6 * zoomed.boardH && zoomed.tileW <= zoomed.boardW && zoomed.max === String(most) && zoomed.value === String(most) && /\/preview\//.test(sharp?.src ?? "") && sharp.ready, { presses, most, zoomed, sharp });
    // Scrolled to the end: the first tiles go back to their thumbnails, the last take the
    // preview; only what is near the screen has one.
    const sharpness = `(() => { const t = [...document.querySelectorAll(".projects .board .tile.photo")]; return { tiles: t.length, first: !!t[0]?.querySelector("img.sharp"), last: !!t.at(-1)?.querySelector("img.sharp"), previews: document.querySelectorAll(".projects .board img.sharp").length }; })()`;
    await d.evaluate(`(() => { const b = document.querySelector(".projects .board"); b.scrollTop = b.scrollHeight; })()`);
    await d.sleep(900);
    const scrolledAway = await d.evaluate(sharpness);
    await d.evaluate(`document.querySelector(".projects .board").scrollTop = 0`);
    await d.sleep(900);
    const scrolledBack = await d.evaluate(sharpness);
    check("scrolled away, a tile goes back to its thumbnail; the previews are those near the screen", scrolledAway.tiles >= 4 && !scrolledAway.first && scrolledAway.last && scrolledAway.previews < scrolledAway.tiles && scrolledBack.first && !scrolledBack.last, { scrolledAway, scrolledBack });
    await d.key("f");
    await d.sleep(300);
    await d.key("0", { modifiers: 2 });
    await d.sleep(300);
    const unzoomed = { size: await tileSize(), sharp: await d.evaluate(`document.querySelectorAll(".projects .board img.sharp").length`) };
    check("back to Fit, small tiles take the thumbnails only", unzoomed.size === fitted && unzoomed.sharp === 0, { unzoomed, fitted });

    // The photo strip: Ctrl+J from the board and from the grid, the ⌄ on the splitter, the
    // bar left in its place (a click, a drag up); its height comes back. Ctrl+Alt+B: the pool.
    const stripH = () => d.evaluate(`(() => { const e = document.querySelector(".pane > main"); return e && e.getClientRects().length ? Math.round(e.getBoundingClientRect().height) : 0; })()`);
    const height0 = await stripH();
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.key("j", { modifiers: 2 });
    await d.sleep(300);
    const jOff = { strip: await stripH(), bar: await shownEl(".strip-rail") };
    await d.key("j", { modifiers: 2 });
    await d.sleep(300);
    const jOn = await stripH();
    p = await d.evaluate(CELL(0));
    await d.clickAt(p.x, p.y);
    await d.sleep(200);
    await d.key("j", { modifiers: 2 });
    await d.sleep(300);
    const fromGrid = await stripH();
    await d.key("j", { modifiers: 2 });
    await d.sleep(300);
    check("Ctrl+J hides the photo strip and shows it as tall as it was, from the board and from the grid", height0 > 0 && jOff.strip === 0 && jOff.bar && jOn === height0 && fromGrid === 0 && (await stripH()) === height0, { height0, jOff, jOn, fromGrid });
    await d.press("button.toggle.settings");
    await d.sleep(300);
    const settingsOpen = await shownEl("[aria-labelledby=settings-title]");
    await d.key("j", { modifiers: 2 });
    await d.key("b", { modifiers: 3 });
    await d.sleep(300);
    const underSettings = { strip: await stripH(), pool: await shownEl(".projects .pool") };
    await d.key("Escape");
    await d.sleep(300);
    check("with Settings open, Ctrl+J and Ctrl+Alt+B leave the strip and the pool alone", settingsOpen && underSettings.strip === height0 && underSettings.pool && !(await shownEl("[aria-labelledby=settings-title]")), { settingsOpen, underSettings, height0 });
    await d.click(".splitter .strip-fold");
    await d.sleep(300);
    const chevronOff = { strip: await stripH(), bar: await shownEl(".strip-rail") };
    await d.click(".strip-rail");
    await d.sleep(300);
    const barOn = await stripH();
    await d.click(".splitter .strip-fold");
    await d.sleep(300);
    const bar = await d.evaluate(BOX(".strip-rail"));
    const pane = await d.evaluate(BOX(".pane"));
    await d.drag(bar.x, bar.y, bar.x, bar.y - 260);
    await d.sleep(400);
    const dragged = await stripH();
    const expectedH = Math.round(pane.bottom - (bar.y - 260));
    check("the ⌄ on the splitter hides the strip; its bar brings it back on a click, and opens it to a height dragged up", chevronOff.strip === 0 && chevronOff.bar && barOn === height0 && Math.abs(dragged - expectedH) <= 16 && !(await shownEl(".strip-rail")), { chevronOff, barOn, dragged, expectedH });
    await d.evaluate(`document.querySelector(".splitter").focus()`);
    await d.key("Home");
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.key("b", { modifiers: 3 });
    await d.sleep(300);
    const poolOff = { pool: await shownEl(".projects .pool"), rail: await shownEl(".projects .rail") };
    await d.key("b", { modifiers: 3 });
    await d.sleep(300);
    check("Ctrl+Alt+B folds the pool to its rail and back", !poolOff.pool && poolOff.rail && (await shownEl(".projects .pool")), { poolOff });

    // Two chapters, 2 and 3 slots. The Story tab is tiles in chapters alone: pages pair in a
    // book (its Book settings), so there is no Pairs toggle and `p` lays out no spreads.
    const twoCh = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const rows = (await inv("query", { filter: {}, options: { limit: 5 } })).rows;
      const p = await inv("project_create", { name: "Check tabs" });
      const doc = (await inv("project_doc", { version: p.current })).doc;
      const first = doc.sequence.sections[0].id;
      await inv("project_add_rows", { version: p.current, rows: rows.slice(0, 2), to: { section: first, after: null }, scope: "this" });
      const second = crypto.randomUUID();
      await inv("project_edit", { version: p.current, ops: [{ op: "add_section", id: second, title: "Two", after: first }], label: "chapter", coalesce: null });
      await inv("project_add_rows", { version: p.current, rows: rows.slice(2), to: { section: second, after: null }, scope: "this" });
      localStorage.setItem("project", p.id);
      localStorage.setItem("project-tiles", "64");
      return { id: p.id, version: p.current };
    })()`);
    made.push(twoCh.id);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(400);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(null, null, { fn: `${TILES}.length === 5`, timeout: 10000 }).catch(() => {});
    const story = () => d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_doc", { version: ${JSON.stringify(twoCh.version)} }).then((v) => v.doc.sequence.sections.flatMap((s) => s.slots.map((x) => x.id)))`);
    a = await d.evaluate(TILE(0));
    await d.clickAt(a.x, a.y);
    await d.key("p");
    await d.sleep(300);
    check(
      "the Story tab: no Pairs toggle, and p lays out no spreads",
      await d.evaluate(`!document.querySelector(".projects .spread") && ![...document.querySelectorAll(".projects .bar button")].some((b) => b.innerText.trim() === "Pairs")`),
    );
    check("tabs: Story open, + Book beside it", await d.evaluate(`(document.querySelector(".projects .edition-tabs .tab.on")?.innerText ?? "") === "Story" && !!document.querySelector(".projects .edition-tabs .add")`));

    // + Book: a book of this version, its tab open, the story strip under its spreads.
    await d.click(".projects .edition-tabs .add");
    await answer("Zine");
    const STRIP = `[...document.querySelectorAll(".projects .story-strip [data-slot]")].map((t) => t.dataset.slot)`;
    await d.waitFor(null, null, { fn: `${STRIP}.length === 5`, timeout: 10000 }).catch(() => {});
    const edition = await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_editions", { id: ${JSON.stringify(twoCh.id)} }).then((e) => e[0]?.id ?? null)`);
    const lay = () => d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_edition_layout", { edition: ${JSON.stringify(edition)} })`);
    const stripped = () => d.evaluate(STRIP);
    const SBOX = (k) => BOX(".projects .story-strip [data-slot]", k);
    check(
      "+ Book makes a book tab with the story strip: 5 tiles under 2 chapter labels",
      !!edition && (await stripped()).length === 5 && (await d.evaluate(`document.querySelectorAll(".projects .story-strip .label").length`)) === 2 &&
        (await d.evaluate(`(document.querySelector(".projects .edition-tabs .tab.on")?.innerText ?? "").includes("Zine")`)),
    );
    check("no Sequence / Spreads switch and no Book picker", await d.evaluate(`!document.querySelector(".projects .bar .tabs") && !document.querySelector(".book .top .pick")`));

    // A tile clicked: the spreads show its page.
    before = await stripped();
    a = await d.evaluate(SBOX(4));
    await d.clickAt(a.x, a.y);
    await d.sleep(400);
    const cur = await d.evaluate(`document.querySelector(".book .strip .mini.on")?.dataset.spread ?? null`);
    const holding = (await lay()).book.spreads.find((s) => s.id === cur);
    check("a strip tile picked shows its spread", !!holding && holding.slots.includes(before[4]), { cur });

    // A plain drag moves it in the story (every book follows): 5 → 1.
    const storyWas = await story();
    a = await d.evaluate(SBOX(4));
    b = await d.evaluate(SBOX(0));
    await d.dragDrop(a.x, a.y, b.left + 3, b.y);
    await d.sleep(900);
    check("a plain drag in the strip moves the slot in the story", (await story()).join() === moveTo(storyWas, 4, 0).join() && (await stripped()).join() === moveTo(before, 4, 0).join(), { story: await story(), strip: await stripped() });

    // Alt+drag: this book only. The story stays, the book counts a change, its tab says 1.
    const storyMoved = await story();
    before = await stripped();
    a = await d.evaluate(SBOX(0));
    b = await d.evaluate(SBOX(1));
    await d.dragDrop(a.x, a.y, b.right - 3, b.y, { modifiers: 1 });
    await d.sleep(900);
    let l = await lay();
    check(
      "Alt+drag in the strip moves it in this book only (the tab counts the change)",
      (await story()).join() === storyMoved.join() && l.changes.some((c) => c.type === "moved" && c.slot === before[0]) &&
        (await d.evaluate(`document.querySelector(".projects .edition-tabs .tab.on .count")?.innerText ?? ""`)) === "1",
      { changes: l.changes, strip: await stripped() },
    );
    check("the strip marks the book's own move ↔", await d.evaluate(`!!document.querySelector(".projects .story-strip .tile.mv .mk")`));

    // Ctrl+Z in the tab: the book's move, then the story's.
    await d.key("z", { modifiers: 2 });
    await d.sleep(800);
    l = await lay();
    check("Ctrl+Z undoes the book's move first", !l.changes.some((c) => c.type === "moved") && (await story()).join() === storyMoved.join(), { changes: l.changes });
    await d.key("z", { modifiers: 2 });
    await d.sleep(800);
    check("Ctrl+Z again undoes the story's move", (await story()).join() === storyWas.join(), { story: await story() });

    // Keys: Ctrl+Shift+→ in this book, Ctrl+→ in the story.
    before = await stripped();
    a = await d.evaluate(SBOX(0));
    await d.clickAt(a.x, a.y);
    await d.key("ArrowRight", { modifiers: 2 | 8 });
    await d.sleep(800);
    l = await lay();
    check("Ctrl+Shift+→ moves it one place on in this book only", (await story()).join() === storyWas.join() && (await stripped()).join() === moveTo(before, 0, 1).join() && l.changes.some((c) => c.type === "moved"), { strip: await stripped() });
    await d.key("z", { modifiers: 2 });
    await d.sleep(800);
    await d.key("ArrowRight", { modifiers: 2 });
    await d.sleep(800);
    check("Ctrl+→ moves it one place on in the story", (await story()).join() === moveTo(storyWas, 0, 1).join(), { story: await story() });
    await d.key("z", { modifiers: 2 });
    await d.sleep(800);

    // Keys faster than the changes: each Ctrl+→ steps from the order shown (never back), and
    // Ctrl+Z pressed twice at once still undoes just what was done, the trail in step with
    // the story's and the book's histories.
    a = await d.evaluate(SBOX(0));
    await d.clickAt(a.x, a.y);
    await d.key("ArrowRight", { modifiers: 2 });
    await d.key("ArrowRight", { modifiers: 2 });
    await d.sleep(1500);
    const quick = await story();
    check("Ctrl+→ twice at once: one or two places on in the story, never back", [1, 2].some((k) => quick.join() === moveTo(storyWas, 0, k).join()), { quick });
    await d.key("ArrowRight", { modifiers: 2 | 8 });
    await d.sleep(900);
    await d.key("z", { modifiers: 2 });
    await d.key("z", { modifiers: 2 });
    await d.sleep(1500);
    for (let i = 0; i < 4 && ((await story()).join() !== storyWas.join() || (await lay()).changes.some((c) => c.type === "moved")); i++) {
      await d.key("z", { modifiers: 2 });
      await d.sleep(900);
    }
    l = await lay();
    check("Ctrl+Z pressed twice at once, then again: the story and the book back as they were", (await story()).join() === storyWas.join() && !l.changes.some((c) => c.type === "moved"), { story: await story(), changes: l.changes });

    // Two tiles in the book's own order (swapped here only), moved in the story together:
    // they keep the story's order there (the 3rd and 4th, both of the second chapter).
    a = await d.evaluate(SBOX(2));
    await d.clickAt(a.x, a.y);
    await d.key("ArrowRight", { modifiers: 2 | 8 });
    await d.sleep(900);
    const swapped = await stripped();
    a = await d.evaluate(SBOX(2));
    b = await d.evaluate(SBOX(3));
    await d.clickAt(a.x, a.y);
    await d.clickAt(b.x, b.y, { modifiers: 2 });
    await d.key("ArrowRight", { modifiers: 2 });
    await d.sleep(1200);
    const together = await story();
    check(
      "two tiles in this book's order moved in the story: the story's order of them kept",
      swapped[2] === storyWas[3] && together.indexOf(storyWas[2]) + 1 === together.indexOf(storyWas[3]) && together.join() !== storyWas.join(),
      { swapped, together },
    );
    for (let i = 0; i < 4 && ((await story()).join() !== storyWas.join() || (await lay()).changes.some((c) => c.type === "moved")); i++) {
      await d.key("z", { modifiers: 2 });
      await d.sleep(900);
    }
    check("and Ctrl+Z takes the story and the book back", (await story()).join() === storyWas.join() && !(await lay()).changes.some((c) => c.type === "moved"));

    // The tabs' counts are the shown version's: a book of another version is counted once
    // its version is opened (not left at none until the next change).
    a = await d.evaluate(SBOX(0));
    await d.clickAt(a.x, a.y);
    await d.key("ArrowRight", { modifiers: 2 | 8 });
    await d.sleep(900);
    const firstVersion = await d.evaluate(`document.querySelector(".projects .bar .pick.version b")?.innerText`);
    await d.click(".projects .edition-tabs .tab", "Story");
    await newVersion();
    await d.waitFor(".projects .bar .pick", "(copy)");
    await openVersionCard(firstVersion);
    await d.waitFor(".projects .edition-tabs .tab", "Zine", { timeout: 10000 }).catch(() => {});
    await d.sleep(300);
    const counted = await d.evaluate(`[...document.querySelectorAll(".projects .edition-tabs .tab")].find((t) => t.innerText.includes("Zine"))?.querySelector(".count")?.innerText ?? ""`);
    check("back on the book's version from another: its tab counts its change at once", counted === "1", { counted, firstVersion });
    await d.click(".projects .edition-tabs .tab", "Zine");
    await d.waitFor(null, null, { fn: `${STRIP}.length === 5`, timeout: 10000 }).catch(() => {});
    await d.key("z", { modifiers: 2 });
    await d.sleep(900);
    check("and Ctrl+Z there takes the change back", !(await lay()).changes.some((c) => c.type === "moved"));

    // Delete leaves it out of this book; the book bar's chip restores it.
    a = await d.evaluate(SBOX(2));
    await d.clickAt(a.x, a.y);
    await d.key("Delete");
    await d.sleep(800);
    check(
      "Delete in the strip leaves the slot out of this book (struck through; the bar says 1 left out)",
      (await d.evaluate(`document.querySelectorAll(".projects .story-strip .tile.out").length`)) === 1 &&
        (await d.evaluate(`document.querySelector(".book .top .chip.out")?.innerText ?? ""`)).includes("1 left out") && (await story()).length === 5,
    );
    await d.click(".book .top .chip.out");
    await menuItem("Restore");
    await d.sleep(400);
    check("the left-out chip restores it", (await d.evaluate(`document.querySelectorAll(".projects .story-strip .tile.out").length`)) === 0 && !(await d.evaluate(`!!document.querySelector(".book .top .chip.out")`)));

    // Pairs is a book setting: one photo per spread.
    await d.click(".book .top button", "Book setup");
    await d.waitFor(".book .settings .seg button", "One photo per spread");
    await d.click(".book .settings .seg button", "One photo per spread");
    await d.sleep(800);
    l = await lay();
    check("Book settings › Pairs: one photo per spread", l.book.pairing === "one_per_spread" && l.book.spreads.every((s) => s.slots.length <= 1), { pairing: l.book.pairing, perSpread: l.book.spreads.map((s) => s.slots.length) });
    await d.key("Escape");

    // The tab's menu: Duplicate makes a second book tab.
    await d.rightClick(".projects .edition-tabs .tab", "Zine");
    await menuItem("Duplicate");
    await d.sleep(600);
    check("Duplicate makes a second book, its tab open", (await d.evaluate(`document.querySelectorAll(".projects .edition-tabs .tab").length`)) === 3 && (await d.evaluate(`(document.querySelector(".projects .edition-tabs .tab.on")?.innerText ?? "").includes("copy")`)));
    await d.click(".projects .edition-tabs .tab", "Story");
    await d.sleep(300);
    // The 500 slots are timed at the tile size kept before the check.
    await d.evaluate(keptTiles === null ? `localStorage.removeItem("project-tiles")` : `localStorage.setItem("project-tiles", ${JSON.stringify(keptTiles)})`);

    // 500 slots: made through the app's own calls, then the tab opened on them.
    const big = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const rows = (await inv("query", { filter: {}, options: { limit: 500 } })).rows;
      const p = await inv("project_create", { name: "Check 500" });
      await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
      const doc = (await inv("project_doc", { version: p.current })).doc;
      const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
      const t0 = performance.now();
      const v = await inv("project_edit", { version: p.current, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }], label: "500", coalesce: null });
      const edit = Math.round(performance.now() - t0);
      await inv("project_edition_create", { id: p.id, name: "Big", version: null });
      localStorage.setItem("project", p.id);
      localStorage.setItem("project-tab:" + p.id, "story");
      return { id: p.id, slots: v.doc.sequence.sections[0].slots.length, edit };
    })()`);
    made.push(big.id);
    /** Times from the next `type` event (the click or key itself, not the pointer gliding
     *  to it) until `until` (JS source) holds and two frames are painted. */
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
      await d.waitFor(null, null, { fn: `window.${name} !== null`, timeout: 10000 }).catch(() => {});
      return d.evaluate(`Math.round(window.${name} ?? -1)`);
    };
    await d.click("nav.tabs button", "Photos");
    await d.sleep(500);
    // The tab opened: the project read, its photos' states, and 500 tiles laid out.
    await timer("__shown", "click", `document.querySelectorAll(".projects .board [data-slot]").length >= 500`);
    await d.click("nav.tabs button", "Projects");
    const opened = await timed("__shown");
    // The book's tab (once the tabs are read): its spreads laid out and the strip of 500 tiles.
    await d.waitFor(".projects .edition-tabs .tab", "Big", { timeout: 10000 }).catch(() => {});
    await d.sleep(300);
    await timer("__book", "click", `document.querySelectorAll(".projects .story-strip [data-slot]").length >= 500 && document.querySelectorAll(".book .stage .spread [data-frame]").length > 0`);
    await d.click(".projects .edition-tabs .tab", "Big");
    const bookTab = await timed("__book");
    console.log(JSON.stringify({ timings: { slots: big.slots, editMs: big.edit, openTabMs: opened, bookTabMs: bookTab } }));
    check("500 slots: the tab opens on them in under 300 ms", big.slots === 500 && opened >= 0 && opened < 300, { opened });
    check("500 slots: a book's tab opens with its strip in under 1000 ms", bookTab >= 0 && bookTab < 1000, { bookTab });

    for (const id of made) await d.evaluate(`${invoke("project_delete", { id })}.catch(() => {})`);
    await d.evaluate(`localStorage.removeItem("project"); ${ROOM}`);
    if (keptStrip !== null) await d.evaluate(`localStorage.setItem("strip", ${JSON.stringify(keptStrip)})`);
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
