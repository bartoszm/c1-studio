// Versions of a project and their History. A project of six slots (made through the app's own
// calls), then in the tab, with real mouse and key input, a short pause ending a session
// (`history-gap-ms`, so a check need not wait 20 minutes): the History lists the version's
// sessions newest first, each saying what it changed, and the version as it was made;
// *Save checkpoint…* names the state now and closes its session (a checkpoint row); a tile
// taken out is a new session (*1 removed*); the checkpoint looked at shows its six tiles
// read-only, the one gone now marked −, the keys that edit doing nothing, and *Within this
// session* marks the six it added; *Restore this* is a new revision (*Restored to “Six
// photos”*) that one Ctrl+Z takes back; *Show every change* lists each revision; the tree's
// keys (↓ looks after a moment, Esc back to now, Shift+F10 the row's menu); *New version from
// here…* on an edit makes a version of the sequence as it was then, and *Save as new
// version…* one of the state looked at; the version button shows the versions as cards (where
// each came from), whose ⋯ sets the status (Final names the head) and which open a version;
// "New version with alternates…" makes a version in which a slot shows its other photo, one
// undo showing the first one; Compare marks what the branch has (added, removed, moved) on
// both strips and lists it; two of the changes picked and applied are one revision, and one
// Ctrl+Z takes both back; a chapter removal picked alone keeps its slots, and a pick from a
// stale comparison is refused. The strips zoom to a size of their own (big tiles sharp),
// scroll together, and open a tile in the viewer (Enter, a double-click; Esc back to it);
// Ctrl+0 fits them. *Pick changes…* on a checkpoint looked at (and on its row's menu) compares
// now with it, and a slot taken out since, ticked alone, comes back as one step. Last, 40
// sessions more: the History shows 30, *Show older sessions* the
// rest, none twice, down to *Made*. Only the test instance's library is written; the project
// made is deleted at the end.
// Expected: every step ok, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/versions.mjs --port 9240
const TILES = `[...document.querySelectorAll(".projects .board [data-slot]")].map((t) => t.dataset.slot)`;
const SAID = `document.querySelector(".projects .said")?.innerText ?? ""`;
const BOX = (selector, k = 0) => `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;
const invoke = (cmd, args) => `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`;
/** The keys a version's sequence shows, in order. */
const chosen = (version) =>
  `${invoke("project_doc", { version })}.then((v) => v.doc.sequence.sections.flatMap((s) => s.slots.map((x) => x.kind.chosen ?? x.kind.text ?? "?")))`;
/** The History's rows: kind, its text, NOW or not. */
const ROWS = `[...document.querySelectorAll(".history [role=treeitem]")].map((r) => ({ key: r.dataset.key, kind: ["ses", "cp", "und", "raw", "made"].find((c) => r.classList.contains(c)), text: r.innerText.replace(/\\s+/g, " ").trim(), now: !!r.querySelector(".nowtag"), on: r.classList.contains("on") }))`;
/** The middle of the History's row whose text has `text`. */
const ROW = (text, kind = "") => `(() => { const r = [...document.querySelectorAll(".history [role=treeitem]${kind}")].find((x) => x.innerText.includes(${JSON.stringify(text)})); if (!r) return null; r.scrollIntoView({ block: "nearest" }); const b = r.getBoundingClientRect(); return { x: b.x + 60, y: b.y + 10 }; })()`;
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** How fast the check works: a pause longer than this ends a session. */
const GAP = 400;

export default {
  name: "check-versions",
  title: "Versions of a project and their History",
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
    const said = () => d.evaluate(SAID);
    const rows = () => d.evaluate(ROWS);
    const get = (id) => d.evaluate(invoke("project_get", { id }));
    const menuItem = async (text) => {
      await d.waitFor(".menu[role=menu] button", text);
      await d.sleep(300);
      await d.click(".menu[role=menu] button", text);
      await d.sleep(300);
    };
    const answer = async (value) => {
      await d.waitFor(".confirm", null);
      if (value !== undefined) {
        await d.key("a", { modifiers: 2 });
        await d.type(value, 10);
      }
      await d.key("Enter");
      await d.sleep(700);
    };
    const clickRow = async (text, kind) => {
      const p = await d.evaluate(ROW(text, kind));
      if (!p) throw new Error(`no History row with ${text}`);
      await d.clickAt(p.x, p.y);
      await d.sleep(700);
    };
    /** The versions' cards, under the version button. */
    const cards = async () => {
      if (!(await d.evaluate(`!!document.querySelector(".pop[role=dialog]")`))) await d.click(".projects .bar .pick.version");
      await d.waitFor(".pop[role=dialog] .vmain", null);
      await d.sleep(300);
    };
    const openVersion = async (name) => {
      await cards();
      await d.evaluate(`[...document.querySelectorAll(".pop .vmain")].find((b) => b.querySelector(".vn b")?.innerText === ${JSON.stringify(name)})?.click()`);
      await d.waitFor(".projects .bar .pick b", new RegExp(`^${escape(name)}$`));
      await d.sleep(700);
    };

    // A project of six photos in sequence, the first with an alternate (the seventh), made
    // through the app's calls: revisions 1 (the pool), 2 (the sequence), 3 (the alternate).
    // Projects an earlier run left behind (it stopped half-way) go first.
    await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      for (const p of await inv("project_list")) if (p.meta.name.startsWith("Check versions ")) await inv("project_delete", { id: p.id });
    })()`);
    const name = `Check versions ${new Date().toISOString().slice(0, 19).replace("T", " ")}`;
    const made = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const rows = (await inv("query", { filter: {}, options: { limit: 8 } })).rows;
      const p = await inv("project_create", { name: ${JSON.stringify(name)} });
      await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
      const doc = (await inv("project_doc", { version: p.current })).doc;
      const keys = doc.pool.map((e) => e.photo.key);
      const slots = keys.slice(0, 6).map((k) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [k], chosen: k }, note: "" }));
      await inv("project_edit", { version: p.current, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }], label: "Add 6 photos to the sequence", coalesce: null });
      await inv("project_edit", { version: p.current, ops: [{ op: "add_alternate", id: slots[0].id, key: keys[6] }], label: "Add an alternate", coalesce: null });
      localStorage.setItem("project", p.id);
      return { id: p.id, version: p.current, keys, slots: slots.map((s) => s.id), section: doc.sequence.sections[0].id };
    })()`);
    const ROOM = `["project-pairs", "side-off", "project-strip-off", "project-pool-off", "project-versions", "project-compare-tiles", "history-every", "history-gap-ms"].forEach((k) => localStorage.removeItem(k))`;
    await d.evaluate(ROOM);
    await d.evaluate(`localStorage.setItem("history-gap-ms", "${GAP}")`);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(GAP + 300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", name);
    await d.waitFor(".projects .board [data-slot]", null);
    check("the project opens on its six slots", (await tiles()).length === 6, (await tiles()).length);

    // The History: one session (its three edits, what they added), the version as made, NOW on it.
    await d.click(".projects .bar .toggle", "History");
    await d.waitFor(".history [role=treeitem].made", null);
    let r = await rows();
    check(
      "the History: one session of three edits saying what it added, the state now, and Made",
      r.length === 2 && r[0].kind === "ses" && r[0].now && /3 edits/.test(r[0].text) && /6 added/.test(r[0].text) && r[1].kind === "made" &&
        (await d.evaluate(`document.querySelector(".history [role=tree]")?.getAttribute("aria-label") ?? ""`)).includes("newest first"),
      r,
    );

    // Save checkpoint…: the state now named; its session closes on it.
    await d.click(".history .save", "Save checkpoint");
    await answer("Six photos");
    await d.waitFor(".history [role=treeitem].cp", "Six photos");
    r = await rows();
    const saveNow = await d.evaluate(`document.querySelector(".history .save")?.innerText ?? ""`);
    check("Save checkpoint… names the state now: a checkpoint row, the button says Rename…", r[0].kind === "cp" && r[0].text.includes("Six photos") && saveNow.startsWith("Rename"), { r, saveNow });

    // A tile taken out (Delete), after a pause: a new session, newest, saying 1 removed.
    let p = await d.evaluate(BOX(".projects .board [data-slot]", 5));
    await d.clickAt(p.x, p.y);
    await d.key("Delete");
    await d.sleep(900);
    r = await rows();
    check(
      "a tile taken out after a pause: a new session at the top, 1 edit, 1 removed",
      (await tiles()).length === 5 && r[0].kind === "ses" && r[0].now && /1 edit\b/.test(r[0].text) && /1 removed/.test(r[0].text) && r[1].kind === "cp",
      r.slice(0, 2),
    );

    // The checkpoint looked at: six tiles, read-only, the one taken out since marked gone now.
    await clickRow("Six photos", ".cp");
    await d.waitFor(".projects .past", null);
    const MARKS = `({ tiles: document.querySelectorAll(".projects .board [data-slot]").length, rm: document.querySelectorAll(".projects .board .mk.rm").length, ad: document.querySelectorAll(".projects .board .mk.ad").length, banner: document.querySelector(".projects .past")?.innerText ?? "" })`;
    const since = await d.evaluate(MARKS);
    // Read-only means the keys too: Ctrl+Z, Ctrl+Y and Delete move nothing, and say why;
    // the bar's ↶ ↷ are off as well.
    const seen0 = await d.evaluate(BOX(".projects .board [data-slot]", 0));
    await d.clickAt(seen0.x, seen0.y);
    await d.key("z", { modifiers: 2 });
    await d.key("y", { modifiers: 2 });
    await d.key("Delete");
    await d.sleep(500);
    const keysSaid = await said();
    const buttonsOff = await d.evaluate(`[...document.querySelectorAll(".projects .bar .undo button")].every((b) => b.disabled)`);
    const stillHead = (await d.evaluate(invoke("project_doc", { version: made.version }))).rev;
    check(
      "the checkpoint looked at: six tiles read-only, the one gone now marked −, the keys that edit do nothing, the head stays",
      since.tiles === 6 && since.rm === 1 && /gone now/.test(since.banner) && /read-only/.test(since.banner) && keysSaid.includes("read-only") && buttonsOff && stillHead === 4,
      { since, keysSaid, buttonsOff, stillHead },
    );
    await d.click(".projects .past .seg button", "Within this");
    await d.sleep(800);
    const within = await d.evaluate(MARKS);
    check("Within this session: the six tiles it added marked +", within.tiles === 6 && within.ad === 6 && within.rm === 0, within);

    // Restore this: a new revision on the head, the six back; one Ctrl+Z goes back to five.
    await d.click(".projects .past button", "Restore this");
    await d.sleep(900);
    const restored = await d.evaluate(invoke("project_history", { version: made.version }));
    const restoredHead = restored.revisions.find((x) => x.rev === restored.head.rev);
    const restoredTiles = (await tiles()).length;
    r = await rows();
    p = await d.evaluate(BOX(".projects .board [data-slot]", 0));
    await d.clickAt(p.x, p.y);
    await d.key("z", { modifiers: 2 });
    await d.sleep(700);
    const undone = { rev: (await d.evaluate(invoke("project_doc", { version: made.version }))).rev, tiles: (await tiles()).length };
    await d.key("y", { modifiers: 2 });
    await d.sleep(700);
    const redone = { rev: (await d.evaluate(invoke("project_doc", { version: made.version }))).rev, tiles: (await tiles()).length };
    check(
      "Restore this: a new revision (Restored to “Six photos”, from revision 3), six tiles; Ctrl+Z back to five, Ctrl+Y six again",
      !(await d.evaluate(`!!document.querySelector(".projects .past")`)) && restoredHead?.rev === 5 && restoredHead.label === "Restored to “Six photos”" && restoredHead.restored === 3 &&
        restoredHead.parent === 4 && restoredTiles === 6 && r[0].text.includes("Restored to") && undone.rev === 4 && undone.tiles === 5 && redone.rev === 5 && redone.tiles === 6,
      { restoredHead, restoredTiles, top: r[0], undone, redone },
    );

    // Show every change: each revision a row of its own, under its session.
    await d.click(".history label.every", "Show every change");
    await d.sleep(500);
    r = await rows();
    const raws = r.filter((x) => x.kind === "raw");
    check(
      "Show every change: a row per revision (5), the restore among them",
      raws.length === 5 && raws.some((x) => x.text.includes("Restored to")) && raws.some((x) => x.text.includes("Add 6 photos to the sequence")),
      raws.map((x) => x.text),
    );

    // The tree's keys: ↓ looks at the next row after a moment; Space on it keeps looking;
    // Shift+F10 opens the row's menu, and Esc closes it and no more; Esc again goes back to
    // now.
    await d.evaluate(`document.querySelector(".history [role=treeitem][tabindex='0']")?.focus()`);
    await d.key("Home");
    await d.key("ArrowDown");
    await d.sleep(900);
    const LOOKED = `({ past: !!document.querySelector(".projects .past"), on: document.querySelector(".history [role=treeitem].on")?.dataset.key ?? null, focus: document.activeElement?.dataset?.key ?? null, menu: !!document.querySelector(".history-menu") })`;
    const lookedByKey = await d.evaluate(LOOKED);
    await d.key(" ");
    await d.sleep(500);
    const keptBySpace = await d.evaluate(LOOKED);
    await d.key("F10", { modifiers: 8 });
    await d.sleep(400);
    const keyMenu = await d.evaluate(`[...document.querySelectorAll(".history-menu button")].map((b) => b.innerText.split("\\n")[0].trim())`);
    await d.key("Escape");
    await d.sleep(400);
    const menuClosed = await d.evaluate(LOOKED);
    await d.key("Escape");
    await d.sleep(500);
    const backByKey = await d.evaluate(`!document.querySelector(".projects .past")`);
    check(
      "the tree's keys: ↓ looks at the next row a moment later, Space keeps it, Shift+F10 the row's menu, Esc closes the menu and keeps looking, Esc again back to now",
      lookedByKey.past && lookedByKey.on === lookedByKey.focus && keptBySpace.past && keptBySpace.on === lookedByKey.on &&
        keyMenu.join("|").startsWith("Preview|Restore to here") && !menuClosed.menu && menuClosed.past && menuClosed.focus === lookedByKey.on && backByKey,
      { lookedByKey, keptBySpace, keyMenu, menuClosed, backByKey },
    );

    // New version from here…, on the sequence of six before the alternate: a version of it
    // as it was then, opened; its card says where it came from.
    const raw = await d.evaluate(`(() => { const r = [...document.querySelectorAll(".history [role=treeitem].raw")].find((x) => x.innerText.includes("Add 6 photos to the sequence")); r?.scrollIntoView({ block: "nearest" }); const b = r?.querySelector(".more")?.getBoundingClientRect(); return b ? { x: b.x + b.width / 2, y: b.y + b.height / 2 } : null; })()`);
    await d.clickAt(raw.x, raw.y);
    await menuItem("New version from here");
    await answer("Branched");
    await d.waitFor(".projects .bar .pick b", "Branched");
    await d.sleep(500);
    let project = await get(made.id);
    const branched = project.versions.find((v) => v.meta.name === "Branched");
    const branchKeys = await d.evaluate(chosen(branched.id));
    await cards();
    const cardTexts = await d.evaluate(`[...document.querySelectorAll(".pop .vmain")].map((b) => b.innerText.replace(/\\s+/g, " "))`);
    check(
      "New version from here…: a version of the sequence at revision 2, opened; its card says from Version 1",
      !!branched && branched.meta.from?.[0] === made.version && branched.meta.from?.[1] === 2 && project.current === branched.id &&
        branchKeys.join() === made.keys.slice(0, 6).join() && (await tiles()).length === 6 && cardTexts.some((t) => t.includes("Branched") && t.includes("from Version 1")),
      { from: branched?.meta.from, branchKeys, cardTexts },
    );

    // Its status set to Final on its card: the head revision is named "Final" (a checkpoint).
    await d.evaluate(`document.querySelector(".pop .vmain[aria-current=true]")?.parentElement?.querySelector(".more")?.click()`);
    await menuItem("Set status");
    await menuItem("Final");
    await d.sleep(900);
    project = await get(made.id);
    r = await rows();
    check(
      "status Final on the card names the head revision “Final”: a checkpoint in the History",
      project.versions.find((v) => v.id === branched.id)?.meta.status === "final" && ((r[0].kind === "cp" && r[0].text.includes("Final")) || (r[0].kind === "made" && r[0].text.includes("◆ Final"))),
      { top: r[0], said: await said() },
    );

    // Save as new version…, from the checkpoint of Version 1 looked at.
    await openVersion("Version 1");
    await d.waitFor(".history [role=treeitem].cp", "Six photos");
    await clickRow("Six photos", ".cp");
    await d.waitFor(".projects .past", null);
    await d.click(".projects .past button", "Save as new version");
    await answer("From the checkpoint");
    await d.waitFor(".projects .bar .pick b", "From the checkpoint");
    await d.sleep(500);
    project = await get(made.id);
    const fromCp = project.versions.find((v) => v.meta.name === "From the checkpoint");
    check(
      "Save as new version… from the state looked at: a version of revision 3, opened",
      !!fromCp && fromCp.meta.from?.[0] === made.version && fromCp.meta.from?.[1] === 3 && project.current === fromCp.id && (await tiles()).length === 6,
      fromCp?.meta.from,
    );

    // New version with alternates: the first slot shows its other photo; one undo there
    // shows the first one again.
    await openVersion("Version 1");
    await cards();
    await d.click(".pop .foot button", "New version with alternates");
    await d.waitFor(".promote .alt", null);
    await d.click(".promote .alt:not(.was)");
    await d.sleep(200);
    await d.click(".promote footer .toggle", "Make the version");
    await d.waitFor(".projects .bar .pick b", "(alternates)");
    await d.sleep(500);
    project = await get(made.id);
    const promoted = project.versions.find((v) => v.meta.name.includes("(alternates)"));
    const promotedKeys = await d.evaluate(chosen(promoted.id));
    const promotedHist = await d.evaluate(invoke("project_history", { version: promoted.id }));
    const promotedTop = promotedHist.revisions.find((x) => x.rev === promotedHist.head.rev);
    const tileNow = await d.evaluate(BOX(".projects .board [data-slot]", 0));
    await d.clickAt(tileNow.x, tileNow.y);
    await d.key("z", { modifiers: 2 });
    await d.sleep(600);
    const undoneAlt = await d.evaluate(chosen(promoted.id));
    await d.key("y", { modifiers: 2 });
    await d.sleep(600);
    check(
      "New version with alternates: the slot shows its other photo; one undo shows the first",
      project.current === promoted.id && promoted.meta.from?.[0] === made.version && promotedKeys[0] === made.keys[6] && promotedKeys.length === 6 &&
        promotedTop?.label === "Promote 1 alternate" && undoneAlt[0] === made.keys[0],
      { promotedKeys: promotedKeys.slice(0, 2), head: promotedTop?.label, undone: undoneAlt[0] },
    );

    // The branch changed through the app's calls: its last slot first, its second out, and
    // a text after its fourth. Then the first version compared with it: marks on both strips,
    // and the changes listed (and the first slot's alternate, which the branch has not).
    const bs = (await d.evaluate(invoke("project_doc", { version: branched.id }))).doc.sequence.sections[0].slots.map((s) => s.id);
    await d.evaluate(invoke("project_edit", {
      version: branched.id,
      ops: [
        { op: "move_slots", ids: [bs[5]], section: made.section, after: null },
        { op: "remove_slots", ids: [bs[1]] },
        { op: "insert_slots", section: made.section, after: bs[3], slots: [{ id: "b0000000-0000-4000-8000-000000000001", kind: { type: "text", text: "Interlude" }, note: "" }] },
      ],
      label: "Changes of the branch",
      coalesce: null,
    }));
    await openVersion("Version 1");
    await d.click(".projects .bar .toggle", "Compare");
    await d.waitFor(".compare .head select", null);
    await d.choose(".compare select[aria-label='Version B']", branched.id);
    await d.waitFor(".compare .count", /^4 differences$/i, { timeout: 8000 }).catch(() => {});
    const shown = await d.evaluate(`({
      count: document.querySelector(".compare .count")?.innerText.toLowerCase(),
      add: document.querySelectorAll(".compare .ct.m-add").length,
      rem: document.querySelectorAll(".compare .ct.m-rem").length,
      mov: document.querySelectorAll(".compare .ct.m-mov").length,
      chg: document.querySelectorAll(".compare .ct.m-chg").length,
      items: [...document.querySelectorAll(".compare li .tag")].map((t) => t.innerText),
    })`);
    check(
      "Compare: four differences, marked added, removed, moved and changed on the strips, and listed",
      shown.count === "4 differences" && shown.add === 1 && shown.rem === 1 && shown.mov === 2 && shown.chg === 2 && shown.items.length === 4,
      shown,
    );

    // Two of the four picked and applied: one revision of the first version, said so; then
    // one Ctrl+Z takes both back.
    const before = await d.evaluate(chosen(made.version));
    const revsBefore = (await d.evaluate(invoke("project_history", { version: made.version }))).revisions.length;
    const boxes = await d.evaluate(`[...document.querySelectorAll(".compare li")].map((li) => li.querySelector(".tag")?.innerText)`);
    const pick = ["moved", "added"].map((t) => boxes.findIndex((b) => b?.toLowerCase() === t));
    for (const k of pick) {
      const b = await d.evaluate(BOX(".compare li input[type=checkbox]", k));
      await d.clickAt(b.x, b.y);
      await d.sleep(150);
    }
    await d.click(".compare .apply .toggle", "Apply selected");
    await d.waitFor(".compare .count", /^2 differences$/i, { timeout: 8000 }).catch(() => {});
    const after = await d.evaluate(chosen(made.version));
    const revsAfter = (await d.evaluate(invoke("project_history", { version: made.version }))).revisions.length;
    const saidPick = await said();
    check(
      "two of four changes applied: one revision, the two left still listed",
      pick.every((k) => k >= 0) && revsAfter === revsBefore + 1 && after.length === 7 && after[0] === before[5] && after.includes("Interlude") &&
        (await d.evaluate(`document.querySelector(".compare .count")?.innerText.toLowerCase()`)) === "2 differences" && saidPick.includes("Brought 2 changes"),
      { pick, before, after, revsBefore, revsAfter, saidPick },
    );
    await d.key("z", { modifiers: 2 });
    await d.waitFor(".compare .count", /^4 differences$/i, { timeout: 8000 }).catch(() => {});
    const reverted = await d.evaluate(chosen(made.version));
    check(
      "one Ctrl+Z takes both changes back",
      reverted.join() === before.join() && (await d.evaluate(`document.querySelector(".compare .count")?.innerText.toLowerCase()`)) === "4 differences",
      { reverted },
    );
    await d.key("Escape");
    await d.sleep(300);

    // A chapter another version removed with its slots, picked alone: the chapter goes, its
    // slots stay (in the chapter before). First, the first version gets a chapter "Night"
    // of its last two slots, and a copy of it ("No night") loses that chapter and them,
    // through the app's calls; the tab is opened again to read them.
    const night = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const a = (await inv("project_doc", { version: ${JSON.stringify(made.version)} })).doc;
      const ids = a.sequence.sections[0].slots.map((s) => s.id);
      const section = "c0000000-0000-4000-8000-0000000000a1";
      await inv("project_edit", { version: ${JSON.stringify(made.version)}, ops: [
        { op: "add_section", id: section, title: "Night", after: a.sequence.sections[0].id },
        { op: "move_slots", ids: ids.slice(-2), section, after: null },
      ], label: "Night", coalesce: null });
      const c = await inv("project_fork", { version: ${JSON.stringify(made.version)}, name: "No night", rev: null });
      await inv("project_update", { id: ${JSON.stringify(made.id)}, update: { current: ${JSON.stringify(made.version)} } });
      await inv("project_edit", { version: c.version, ops: [{ op: "remove_section", id: section }], label: "No night", coalesce: null });
      return { c: c.version, ids, section };
    })()`);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", /^Version 1$/);
    await d.waitFor(".projects .board [data-slot]", null);
    await d.click(".projects .bar .toggle", "Compare");
    await d.waitFor(".compare .head select", null);
    await d.choose(".compare select[aria-label='Version B']", night.c);
    await d.waitFor(".compare .count", /^3 differences$/i, { timeout: 8000 }).catch(() => {});
    const tags = await d.evaluate(`[...document.querySelectorAll(".compare li .tag")].map((t) => t.innerText.toLowerCase())`);
    const chapterAt = tags.indexOf("chapter removed");
    let box = await d.evaluate(BOX(".compare li input[type=checkbox]", chapterAt));
    await d.clickAt(box.x, box.y);
    await d.sleep(200);

    // "No night" changed after the comparison (a note on a slot): the pick is refused,
    // nothing changes, and the two are compared again, the tick kept (its change is the same).
    await d.evaluate(invoke("project_edit", { version: night.c, ops: [{ op: "note_slot", id: night.ids[0], note: "later" }], label: "Note", coalesce: null }));
    const aRev = (await d.evaluate(invoke("project_doc", { version: made.version }))).rev;
    await d.click(".compare .apply .toggle", "Apply selected");
    await d.waitFor(".compare .count", /^4 differences$/i, { timeout: 8000 }).catch(() => {});
    const refused = {
      said: await said(),
      count: await d.evaluate(`document.querySelector(".compare .count")?.innerText.toLowerCase()`),
      rev: (await d.evaluate(invoke("project_doc", { version: made.version }))).rev,
      ticked: await d.evaluate(`[...document.querySelectorAll(".compare li")].filter((li) => li.querySelector("input").checked).map((li) => li.querySelector(".tag").innerText.toLowerCase())`),
    };
    check(
      "a pick from a comparison the other version changed since is refused, compared again, the same change still ticked",
      chapterAt >= 0 && refused.said.includes("changed since") && refused.count === "4 differences" && refused.rev === aRev && refused.ticked.join() === "chapter removed",
      { tags, refused },
    );

    // Applied now: the chapter is gone, its two slots are not.
    await d.click(".compare .apply .toggle", "Apply selected");
    await d.waitFor(".compare .count", /^3 differences$/i, { timeout: 8000 }).catch(() => {});
    const kept = (await d.evaluate(invoke("project_doc", { version: made.version }))).doc.sequence;
    check(
      "the chapter removal picked alone: the chapter goes, its slots stay in the chapter before",
      kept.sections.length === 1 && kept.sections[0].slots.map((s) => s.id).join() === night.ids.join(),
      { sections: kept.sections.map((s) => [s.title, s.slots.length]) },
    );
    await d.key("z", { modifiers: 2 });
    await d.sleep(600);
    const back2 = (await d.evaluate(invoke("project_doc", { version: made.version }))).doc.sequence.sections.map((s) => s.slots.length);
    check("one Ctrl+Z brings the chapter back with its slots", back2.join() === `${night.ids.length - 2},2`, back2);
    await d.key("Escape");
    await d.sleep(300);

    // The strips zoomed. Version 1 gets eight text slots after its photos and a copy of it,
    // "Long", three more, so that big tiles run past the view on both strips.
    const long = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const texts = (n, from) => Array.from({ length: n }, (_, i) => ({ id: crypto.randomUUID(), kind: { type: "text", text: "Text " + (from + i) }, note: "" }));
      const end = async (version, slots, label) => {
        const last = (await inv("project_doc", { version })).doc.sequence.sections.at(-1);
        await inv("project_edit", { version, ops: [{ op: "insert_slots", section: last.id, after: last.slots.at(-1)?.id ?? null, slots }], label, coalesce: null });
      };
      await end(${JSON.stringify(made.version)}, texts(8, 1), "Texts");
      const c = await inv("project_fork", { version: ${JSON.stringify(made.version)}, name: "Long", rev: null });
      await inv("project_update", { id: ${JSON.stringify(made.id)}, update: { current: ${JSON.stringify(made.version)} } });
      await end(c.version, texts(3, 9), "More texts");
      return { c: c.version };
    })()`);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", /^Version 1$/);
    await d.waitFor(".projects .board [data-slot]", null);
    const seqSize = await d.evaluate(`localStorage.getItem("project-tiles")`);
    // A screen of three device pixels to the CSS pixel: big tiles are past a thumbnail's
    // 450 px there, as on a 4K screen. Set before the comparison opens: an emulated density
    // does not say it changed, as a window moved to another screen does.
    await d.send("Emulation.setDeviceMetricsOverride", { width: d.WIDTH, height: d.HEIGHT, deviceScaleFactor: 3, mobile: false });
    await d.click(".projects .bar .toggle", "Compare");
    await d.waitFor(".compare .head select", null);
    await d.choose(".compare select[aria-label='Version B']", long.c);
    await d.waitFor(".compare .count", /^3 differences$/i, { timeout: 8000 }).catch(() => {});
    // Focus (F, on a tile): the comparison has the window to itself.
    const tile0 = await d.evaluate(BOX(".compare .strip .ct", 0));
    await d.clickAt(tile0.x, tile0.y);
    await d.key("f");
    await d.sleep(400);
    const focusedRoom = await d.evaluate(`({ versions: !!document.querySelector(".history"), said: ${SAID} })`);
    const SIZES = `(() => {
      const c = document.querySelector(".compare").getBoundingClientRect();
      const r = document.querySelector(".compare .head input[type=range]");
      const strips = [...document.querySelectorAll(".compare .strip")];
      const list = document.querySelector(".compare .changes ul").getBoundingClientRect();
      const mark = document.querySelector(".compare .ct i");
      return {
        tile: Math.round(document.querySelector(".compare .ct").getBoundingClientRect().width), max: +r.max, value: +r.value, min: +r.min,
        strips: strips.map((s) => { const b = s.getBoundingClientRect(); return { top: Math.round(b.top), bottom: Math.round(b.bottom), left: Math.round(s.scrollLeft), over: s.scrollWidth - s.clientWidth }; }),
        list: Math.round(list.height), listIn: list.bottom <= c.bottom + 1, mark: parseFloat(getComputedStyle(mark).fontSize),
        dpr: devicePixelRatio, kept: localStorage.getItem("project-compare-tiles"), barSlider: !!document.querySelector(".projects .bar input[type=range]"),
      };
    })()`;
    const small = await d.evaluate(SIZES);
    // Ctrl+wheel over the comparison, one notch: bigger.
    const stripA = await d.evaluate(BOX(".compare .strip", 0));
    await d.wheel(stripA.x, stripA.y, -100, { steps: 1, modifiers: 2 });
    await d.sleep(200);
    const wheeled = await d.evaluate(SIZES);
    // Ctrl+plus up to the end, on A's first tile.
    const firstA = await d.evaluate(BOX(".compare .strip .ct", 0));
    await d.clickAt(firstA.x, firstA.y);
    let presses = 0;
    for (let last = -1; presses < 30; presses++) {
      const now = (await d.evaluate(SIZES)).tile;
      if (now === last) break;
      last = now;
      await d.key("=", { modifiers: 2 });
      await d.sleep(120);
    }
    const big = await d.evaluate(SIZES);
    const SHARP = `(() => { const s = document.querySelector(".compare .ct img.sharp"); return { src: s?.getAttribute("src") ?? null, ready: !!s?.classList.contains("ready"), previews: document.querySelectorAll(".compare img.sharp").length, tiles: document.querySelectorAll(".compare .ct").length }; })()`;
    let sharp = null;
    for (let i = 0; i < 40; i++) {
      await d.sleep(150);
      sharp = await d.evaluate(SHARP);
      if (sharp.ready) break;
    }
    check(
      "the strips zoom (Ctrl+wheel, Ctrl+plus) to their own size, both strips and the list in view, marks readable; big tiles take the preview",
      !focusedRoom.versions && focusedRoom.said.includes("only the comparison") &&
        small.tile === 68 && !small.barSlider && wheeled.tile > small.tile &&
        big.tile === big.max && big.value === big.max && big.tile >= 150 && big.tile * big.dpr > 560 &&
        big.strips[1].top >= big.strips[0].bottom && big.list >= 60 && big.listIn && big.mark >= 12 &&
        big.kept === String(big.tile) && (await d.evaluate(`localStorage.getItem("project-tiles")`)) === seqSize &&
        /\/preview\//.test(sharp?.src ?? "") && sharp.ready && sharp.previews < sharp.tiles,
      { focusedRoom, small, wheeled: wheeled.tile, presses, big, sharp },
    );

    // The two strips scroll together: the wheel over A scrolls both across, over B back.
    await d.wheel(stripA.x, (await d.evaluate(BOX(".compare .strip", 0))).y, 600);
    await d.sleep(300);
    const across = (await d.evaluate(SIZES)).strips;
    const stripB = await d.evaluate(BOX(".compare .strip", 1));
    await d.wheel(stripB.x, stripB.y, -250);
    await d.sleep(300);
    const back3 = (await d.evaluate(SIZES)).strips;
    check(
      "the two strips scroll together, so a position in A stays over the same one in B",
      across[0].over > 0 && across[1].over > 0 && across[0].left > 0 && Math.abs(across[0].left - across[1].left) <= 1 &&
        back3[1].left < across[1].left && Math.abs(back3[0].left - back3[1].left) <= 1,
      { across, back3 },
    );

    // Enter on a tile opens its photo in the viewer; Esc comes back to that tile, still
    // comparing. A double-click does as Enter.
    await d.evaluate(`document.querySelectorAll(".compare .strip")[1].scrollLeft = 0`);
    await d.sleep(200);
    const tileB = await d.evaluate(`(() => { const t = document.querySelectorAll(".compare .strip")[1].querySelectorAll(".ct")[1]; t.focus(); return t.dataset.tile; })()`);
    await d.key("Enter");
    await d.waitFor(".viewer", null, { timeout: 5000 }).catch(() => {});
    const opened = await d.evaluate(`!!document.querySelector(".viewer")`);
    await d.key("Escape");
    await d.sleep(400);
    const returned = await d.evaluate(`({ viewer: !!document.querySelector(".viewer"), compare: !!document.querySelector(".compare"), focus: document.activeElement?.dataset?.tile ?? null })`);
    const firstTile = await d.evaluate(BOX(".compare .strip .ct", 0));
    await d.clickAt(firstTile.x, firstTile.y);
    await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: firstTile.x, y: firstTile.y, button: "left", clickCount: 2 });
    await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: firstTile.x, y: firstTile.y, button: "left", clickCount: 2 });
    await d.waitFor(".viewer", null, { timeout: 5000 }).catch(() => {});
    const dbl = await d.evaluate(`!!document.querySelector(".viewer")`);
    await d.key("Escape");
    await d.sleep(400);
    check(
      "Enter on a tile opens its photo in the viewer, Esc comes back to that tile (still comparing); a double-click opens it too",
      opened && !returned.viewer && returned.compare && returned.focus === tileB && dbl && !(await d.evaluate(`!!document.querySelector(".viewer")`)) &&
        (await d.evaluate(`!!document.querySelector(".compare")`)),
      { opened, returned, tileB, dbl },
    );

    // Ctrl+0: both strips across the view, none scrolling.
    await d.key("0", { modifiers: 2 });
    await d.sleep(300);
    const fitted = await d.evaluate(SIZES);
    check(
      "Ctrl+0 makes both strips fit across the view",
      fitted.tile < big.tile && fitted.tile > fitted.min && fitted.tile === fitted.value && fitted.strips.every((s) => s.over <= 1 && s.left === 0) && fitted.kept === String(fitted.tile),
      fitted,
    );
    await d.send("Emulation.setDeviceMetricsOverride", { width: d.WIDTH, height: d.HEIGHT, deviceScaleFactor: 1, mobile: false });
    await d.key("f");
    await d.sleep(300);
    await d.key("Escape");
    await d.sleep(300);

    // Changes picked from a past state (H2). Version 1 named "Before pick", then its last
    // slot taken out and a note put on its first, through the app's calls. The checkpoint
    // looked at: *Pick changes…* compares now with it (B marked "as of “Before pick”"), and
    // the slot ticked alone comes back as one step, named after the checkpoint, the note
    // staying; one Ctrl+Z takes it out again. The row's menu has *Pick changes from here…* too.
    const pickSetup = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const v = ${JSON.stringify(made.version)};
      const at = await inv("project_doc", { version: v });
      await inv("project_name_revision", { version: v, rev: at.rev, name: "Before pick" });
      const slots = at.doc.sequence.sections.flatMap((s) => s.slots);
      const last = slots[slots.length - 1].id;
      await inv("project_edit", { version: v, ops: [{ op: "remove_slots", ids: [last] }], label: "Check: take one out", coalesce: null });
      await inv("project_edit", { version: v, ops: [{ op: "note_slot", id: slots[0].id, note: "kept" }], label: "Check: a note", coalesce: null });
      return { n: slots.length, last, first: slots[0].id };
    })()`);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", /^Version 1$/);
    if (!(await d.evaluate(`!!document.querySelector(".history")`))) await d.click(".projects .bar .toggle", "History");
    await d.waitFor(".history [role=treeitem].cp", "Before pick");
    await clickRow("Before pick", ".cp");
    await d.waitFor(".projects .past", null);
    await d.click(".projects .past button", "Pick changes");
    await d.waitFor(".compare .past-b", /Before pick/i);
    await d.waitFor(".compare .count", /^2 differences$/i, { timeout: 8000 }).catch(() => {});
    const pickSeen = await d.evaluate(`({ chip: document.querySelector(".compare .past-b")?.innerText ?? "", count: document.querySelector(".compare .count")?.innerText ?? "", keys: [...document.querySelectorAll(".compare li[data-key]")].map((l) => l.dataset.key), swapOff: document.querySelector(".compare [aria-label='Swap A and B']")?.disabled, past: !!document.querySelector(".projects .past") })`);
    check(
      "Pick changes… on a checkpoint looked at: Compare with B as of “Before pick”, the slot taken out and the note listed, no swap",
      /as of “Before pick”/i.test(pickSeen.chip) && /^2 differences$/i.test(pickSeen.count) && pickSeen.keys.some((k) => k.startsWith("added:")) && pickSeen.swapOff && !pickSeen.past,
      pickSeen,
    );
    p = await d.evaluate(BOX(".compare li[data-key^='added:'] input"));
    await d.clickAt(p.x, p.y);
    await d.sleep(200);
    await d.click(".compare .apply .toggle", "Apply selected");
    await d.waitFor(".compare .count", /^1 difference$/i, { timeout: 8000 }).catch(() => {});
    const picked = await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const v = ${JSON.stringify(made.version)};
      const doc = (await inv("project_doc", { version: v })).doc;
      const h = await inv("project_history", { version: v });
      const slots = doc.sequence.sections.flatMap((s) => s.slots);
      return { n: slots.length, back: slots.some((s) => s.id === ${JSON.stringify(pickSetup.last)}), note: slots.find((s) => s.id === ${JSON.stringify(pickSetup.first)})?.note, label: h.revisions.find((x) => x.rev === h.head.rev)?.label };
    })()`);
    const pickSaid = await said();
    check(
      "the slot ticked alone comes back as one step named after the checkpoint, the note stays",
      picked.n === pickSetup.n && picked.back && picked.note === "kept" && picked.label === "Bring 1 change from “Version 1” at “Before pick”" && /Brought 1 change/.test(pickSaid),
      { picked, pickSaid },
    );
    await d.key("z", { modifiers: 2 });
    await d.sleep(700);
    const pickUndone = (await d.evaluate(chosen(made.version))).length;
    check("one Ctrl+Z takes the slot brought back out again", pickUndone === pickSetup.n - 1, pickUndone);
    await d.key("Escape");
    await d.sleep(300);
    // The row's menu: Pick changes from here… opens the same comparison.
    await d.evaluate(`[...document.querySelectorAll(".history [role=treeitem].cp")].find((r) => r.innerText.includes("Before pick"))?.focus()`);
    await d.key("F10", { modifiers: 8 });
    await menuItem("Pick changes from here");
    await d.waitFor(".compare .past-b", /Before pick/i, { timeout: 8000 }).catch(() => {});
    const fromMenu = await d.evaluate(`document.querySelector(".compare .past-b")?.innerText ?? ""`);
    check("the row's menu: Pick changes from here… compares now with that state", /Before pick/i.test(fromMenu), fromMenu);
    await d.key("Escape");
    await d.sleep(300);

    // 40 sessions more, through the app's calls, a pause between each: the History shows
    // the newest 30, Show older sessions the rest, none twice, down to Made.
    await d.evaluate(`localStorage.setItem("history-gap-ms", "20")`);
    await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const v = ${JSON.stringify(made.version)};
      const slot = (await inv("project_doc", { version: v })).doc.sequence.sections[0].slots[0].id;
      for (let i = 0; i < 40; i++) {
        await inv("project_edit", { version: v, ops: [{ op: "note_slot", id: slot, note: "n" + i }], label: "Note " + i, coalesce: null });
        await new Promise((r) => setTimeout(r, 40));
      }
    })()`);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", /^Version 1$/);
    if (!(await d.evaluate(`!!document.querySelector(".history")`))) await d.click(".projects .bar .toggle", "History");
    if (await d.evaluate(`document.querySelector(".history label.every input")?.checked`)) await d.click(".history label.every", "Show every change");
    await d.waitFor(".history .older", null);
    const SESSIONS = `(() => { const s = [...document.querySelectorAll(".history [role=treeitem].ses, .history [role=treeitem].cp")].map((r) => r.dataset.key); return { n: s.length, unique: new Set(s).size, made: !!document.querySelector(".history [role=treeitem].made"), older: !!document.querySelector(".history .older") }; })()`;
    const firstPage = await d.evaluate(SESSIONS);
    await d.click(".history .older", "Show older");
    await d.waitFor(".history [role=treeitem].made", null, { timeout: 8000 }).catch(() => {});
    const allPages = await d.evaluate(SESSIONS);
    check(
      "40 sessions more: 30 shown, Show older sessions the rest, none twice, down to Made",
      firstPage.n === 30 && !firstPage.made && firstPage.older && allPages.n > 40 && allPages.unique === allPages.n && allPages.made && !allPages.older,
      { firstPage, allPages },
    );

    await d.evaluate(`${invoke("project_delete", { id: made.id })}.catch(() => {})`);
    await d.evaluate(`localStorage.removeItem("project"); ${ROOM}`);
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
