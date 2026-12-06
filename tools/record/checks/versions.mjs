// P2 of Projects: versions. A project of six slots (made through the app's own calls), then
// in the tab, with real mouse and key input: the Versions panel lists the version and its
// history; a tile taken out is a new revision at the top; "Branch from here…" on an older
// revision makes a version of the sequence as it was then (its origin in the tree); its
// status set to Final names its head revision; back in the first version, Restore on an
// older revision brings it back (Ctrl+Y walks forward, Ctrl+Z back), and looking at a
// revision shows it read-only until Esc; "New version with alternates…" makes a version in
// which a slot shows its other photo, one undo showing the first one; Compare marks what the
// branch has (added, removed, moved) on both strips and lists it; two of the changes picked
// and applied are one revision, and one Ctrl+Z takes both back; a chapter removal picked
// alone keeps its slots, and a pick from a stale comparison is refused. The strips zoom to a
// size of their own (big tiles sharp), scroll together, and open a tile in the viewer (Enter,
// a double-click; Esc back to it); Ctrl+0 fits them. Only the test instance's library is
// written; the project made is deleted at the end.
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
/** The history panel's rows: revision, label, name and state, newest first. */
const HIST = `[...document.querySelectorAll(".versions .hist li:not(.empty):not(.more-rows)")].map((li) => ({ label: li.querySelector(".label")?.innerText, name: li.querySelector(".name")?.innerText ?? null, state: li.className.split(" ").find((c) => ["head", "before", "undone", "branch"].includes(c)) }))`;
/** The button `text` in the history row of the revision labelled `label`. */
const ROW_BUTTON = (label, text) => `(() => { const li = [...document.querySelectorAll(".versions .hist li")].find((l) => l.querySelector(".label")?.innerText === ${JSON.stringify(label)}); const b = [...(li?.querySelectorAll("button") ?? [])].find((b) => b.innerText.trim().startsWith(${JSON.stringify(text)})); if (!b) return null; b.scrollIntoView({ block: "nearest" }); const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;

export default {
  name: "check-versions",
  title: "Versions of a project",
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
    const hist = () => d.evaluate(HIST);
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
    const clickRow = async (label, text) => {
      const p = await d.evaluate(ROW_BUTTON(label, text));
      if (!p) throw new Error(`no ${text} in the history row ${label}`);
      await d.clickAt(p.x, p.y);
      await d.sleep(600);
    };
    const openVersion = async (name) => {
      const exactly = new RegExp(`^${name}$`);
      await d.click(".versions .vn", exactly);
      await d.waitFor(".projects .bar .pick b", exactly);
      await d.sleep(600);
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
    const ROOM = `["project-pairs", "side-off", "project-strip-off", "project-pool-off", "project-versions", "project-compare-tiles"].forEach((k) => localStorage.removeItem(k))`;
    await d.evaluate(ROOM);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", name);
    await d.waitFor(".projects .board [data-slot]", null);
    check("the project opens on its six slots", (await tiles()).length === 6, (await tiles()).length);

    // The Versions panel: the tree of one version, and its history, newest first.
    await d.click(".projects .bar .toggle", "Versions");
    await d.waitFor(".versions .hist li .label", "Add an alternate");
    let rows = await hist();
    const tree = await d.evaluate(`[...document.querySelectorAll(".versions .vi")].map((v) => v.innerText)`);
    check(
      "the Versions panel: one version, first version; four revisions, the head at the top",
      tree.length === 1 && tree[0].includes("first version") && rows.length === 4 && rows[0].state === "head" && rows[0].label === "Add an alternate" && rows[3].label === "Made",
      { tree, rows },
    );

    // A tile taken out (Delete): a new revision at the top of the history.
    let p = await d.evaluate(BOX(".projects .board [data-slot]", 5));
    await d.clickAt(p.x, p.y);
    await d.key("Delete");
    await d.sleep(700);
    rows = await hist();
    check("a tile taken out is a new revision at the top", (await tiles()).length === 5 && rows.length === 5 && rows[0].state === "head" && rows[1].state === "before", rows.slice(0, 2));

    // Branch from here, on the sequence of six before the alternate: a version of it as it
    // was then, opened, with where it came from in the tree.
    await clickRow("Add 6 photos to the sequence", "Branch from here");
    await answer("Branched");
    await d.waitFor(".projects .bar .pick b", "Branched");
    await d.sleep(500);
    let project = await get(made.id);
    const branched = project.versions.find((v) => v.meta.name === "Branched");
    const branchKeys = await d.evaluate(chosen(branched.id));
    const branchTree = await d.evaluate(`[...document.querySelectorAll(".versions .vi")].map((v) => v.innerText)`);
    check(
      "Branch from here: a version of the sequence at revision 2, opened, its origin in the tree",
      !!branched && branched.meta.from?.[0] === made.version && branched.meta.from?.[1] === 2 && project.current === branched.id &&
        branchKeys.join() === made.keys.slice(0, 6).join() && (await tiles()).length === 6 && branchTree.some((t) => t.includes("Branched") && t.includes("revision 2")),
      { from: branched?.meta.from, branchKeys, branchTree },
    );

    // Its status set to Final in the tree: the head revision is named "Final".
    await d.choose(".versions .vi.on select.st", "final");
    await d.sleep(700);
    rows = await hist();
    project = await get(made.id);
    check(
      "status Final names the head revision “Final”",
      project.versions.find((v) => v.id === branched.id)?.meta.status === "final" && rows[0].state === "head" && rows[0].name === "Final",
      { head: rows[0], said: await said() },
    );

    // Back in the first version: Restore on the sequence of six before the alternate brings
    // it back, nothing deleted; Ctrl+Y walks forward again, Ctrl+Z back.
    await openVersion("Version 1");
    await clickRow("Add 6 photos to the sequence", "Restore");
    let at = await d.evaluate(chosen(made.version));
    rows = await hist();
    const restored = at.length === 6 && at[0] === made.keys[0] && rows.length === 5 && rows.find((r) => r.label === "Add 6 photos to the sequence")?.state === "head";
    const tile = await d.evaluate(BOX(".projects .board [data-slot]", 0));
    await d.clickAt(tile.x, tile.y);
    await d.key("y", { modifiers: 2 });
    await d.sleep(600);
    const forward = await d.evaluate(invoke("project_doc", { version: made.version }));
    await d.key("z", { modifiers: 2 });
    await d.sleep(600);
    const back = await d.evaluate(invoke("project_doc", { version: made.version }));
    check(
      "Restore moves the head back, keeping every revision; Ctrl+Y and Ctrl+Z go on from there",
      restored && forward.rev === 3 && back.rev === 2 && (await tiles()).length === 6,
      { at, rows: rows.map((r) => r.state), forward: forward.rev, back: back.rev, said: await said() },
    );

    // A revision looked at, read-only: the pool alone (no slots) until Esc.
    const poolLabel = (await hist()).at(-2)?.label;
    await d.evaluate(`[...document.querySelectorAll(".versions .hist li")].find((l) => l.querySelector(".label")?.innerText === ${JSON.stringify(poolLabel)})?.querySelector(".what")?.click()`);
    await d.waitFor(".projects .past", null);
    const looking = { tiles: (await tiles()).length, banner: await d.evaluate(`document.querySelector(".projects .past")?.innerText ?? ""`) };
    // Read-only means the keys too: Ctrl+Z, Ctrl+Y and Delete move nothing, and say why;
    // the bar's ↶ ↷ are off as well.
    await d.key("z", { modifiers: 2 });
    await d.key("y", { modifiers: 2 });
    await d.key("Delete");
    await d.sleep(500);
    const keysSaid = await said();
    const buttonsOff = await d.evaluate(`[...document.querySelectorAll(".projects .bar .undo button")].every((b) => b.disabled)`);
    const stillHead = (await d.evaluate(invoke("project_doc", { version: made.version }))).rev;
    const stillLooking = await d.evaluate(`!!document.querySelector(".projects .past")`);
    await d.key("Escape");
    await d.sleep(400);
    check(
      "a revision looked at is shown read-only (Ctrl+Z, Ctrl+Y, Delete do nothing, ↶ ↷ off), the head stays; Esc goes back",
      looking.tiles === 0 && looking.banner.includes("read-only") && stillHead === 2 && stillLooking && keysSaid.includes("read-only") && buttonsOff &&
        (await tiles()).length === 6 && !(await d.evaluate(`!!document.querySelector(".projects .past")`)),
      { looking, stillHead, stillLooking, keysSaid, buttonsOff },
    );

    // New version with alternates: the first slot shows its other photo; one undo there
    // shows the first one again.
    await d.key("y", { modifiers: 2 });
    await d.sleep(600);
    await d.click(".versions .btn", "New version with alternates");
    await d.waitFor(".promote .alt", null);
    await d.click(".promote .alt:not(.was)");
    await d.sleep(200);
    await d.click(".promote footer .toggle", "Make the version");
    await d.waitFor(".projects .bar .pick b", "(alternates)");
    await d.sleep(500);
    project = await get(made.id);
    const promoted = project.versions.find((v) => v.meta.name.includes("(alternates)"));
    const promotedKeys = await d.evaluate(chosen(promoted.id));
    const promotedRows = await hist();
    const tileNow = await d.evaluate(BOX(".projects .board [data-slot]", 0));
    await d.clickAt(tileNow.x, tileNow.y);
    await d.key("z", { modifiers: 2 });
    await d.sleep(600);
    const undone = await d.evaluate(chosen(promoted.id));
    await d.key("y", { modifiers: 2 });
    await d.sleep(600);
    check(
      "New version with alternates: the slot shows its other photo; one undo shows the first",
      project.current === promoted.id && promoted.meta.from?.[0] === made.version && promotedKeys[0] === made.keys[6] && promotedKeys.length === 6 &&
        promotedRows[0].label === "Promote 1 alternate" && undone[0] === made.keys[0],
      { promotedKeys: promotedKeys.slice(0, 2), head: promotedRows[0], undone: undone[0] },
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
    const focusedRoom = await d.evaluate(`({ versions: !!document.querySelector(".versions"), said: ${SAID} })`);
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
    const fitted = await d.evaluate(SIZES);    check(
      "Ctrl+0 makes both strips fit across the view",
      fitted.tile < big.tile && fitted.tile > fitted.min && fitted.tile === fitted.value && fitted.strips.every((s) => s.over <= 1 && s.left === 0) && fitted.kept === String(fitted.tile),
      fitted,
    );
    await d.send("Emulation.setDeviceMetricsOverride", { width: d.WIDTH, height: d.HEIGHT, deviceScaleFactor: 1, mobile: false });
    await d.key("f");
    await d.sleep(300);
    await d.key("Escape");
    await d.sleep(300);

    // An old revision renamed in *named only*: the history held stays the newest hundred,
    // with no gap, and *Show older* still counts from its oldest. Version 1 gets 110 notes
    // and its revision 3 a name, through the app's calls.
    await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const v = ${JSON.stringify(made.version)};
      const slot = (await inv("project_doc", { version: v })).doc.sequence.sections[0].slots[0].id;
      for (let i = 0; i < 110; i++) await inv("project_edit", { version: v, ops: [{ op: "note_slot", id: slot, note: "n" + i }], label: "Note " + i, coalesce: null });
      await inv("project_name_revision", { version: v, rev: 3, name: "Old one" });
    })()`);
    await d.click("nav.tabs button", "Photos");
    await d.sleep(300);
    await d.click("nav.tabs button", "Projects");
    await d.waitFor(".projects .bar .pick b", /^Version 1$/);
    if (!(await d.evaluate(`!!document.querySelector(".versions")`))) await d.click(".projects .bar .toggle", "Versions");
    await d.waitFor(".versions .hist li .label", "Note 109");
    const RUN = `(() => { const revs = [...document.querySelectorAll(".versions .hist li:not(.empty):not(.more-rows)")]; return { rows: revs.length, more: document.querySelector(".versions .more-rows")?.innerText ?? null, named: [...document.querySelectorAll(".versions .hist .name")].map((n) => n.innerText) }; })()`;
    const runBefore = await d.evaluate(RUN);
    await d.click(".versions label.chk", /named only/i);
    await d.waitFor(".versions .hist li .name", "Old one");
    await clickRow("Add an alternate", "Rename");
    await d.waitFor(".versions .hist input.nm", null);
    await d.key("a", { modifiers: 2 });
    await d.type("Older one", 10);
    await d.key("Enter");
    await d.waitFor(".versions .hist li .name", "Older one", { timeout: 5000 }).catch(() => {});
    const namedList = await d.evaluate(RUN);
    await d.click(".versions label.chk", /named only/i);
    await d.sleep(500);
    const runAfter = await d.evaluate(RUN);
    check(
      "an old revision renamed in “named only”: renamed there, the history held still the newest hundred with no gap",
      runBefore.rows === 100 && /Show older \(\d+ more\)/.test(runBefore.more ?? "") && namedList.named.includes("Older one") &&
        runAfter.rows === runBefore.rows && runAfter.more === runBefore.more,
      { runBefore, namedList: namedList.named, runAfter },
    );

    await d.evaluate(`${invoke("project_delete", { id: made.id })}.catch(() => {})`);
    await d.evaluate(`localStorage.removeItem("project"); ${ROOM}`);
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
