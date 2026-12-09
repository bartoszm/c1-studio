// P3 of Projects: a version exported as a Capture One album, in its order. Makes a project
// of five photos (through the app's own calls), exports it from the version menu to a new
// album, writes the queue from the Write window, and reads the album's order back through
// the app and straight from the catalog copy's SQLite. Then moves the last photo first,
// swaps one photo for another, puts one in the app's trash and exports again to the album
// remembered, taking out the one no longer in the version (asked first) and keeping the
// one in the trash: the order, the photos in and out, again in
// both. Real mouse and key input on the dialogs.
//
// Writes to the catalog the instance has open: run it ONLY on a test instance on a copy
// (start.ps1 -Work <dir>); it refuses a catalog under C:\c1_catalogs. The album it makes
// stays in the copy; the project is deleted at the end.
// Expected: every step ok and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/export.mjs --port 9242
import { DatabaseSync } from "node:sqlite";

const invoke = (cmd, args) => `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})})`;
const DIALOG = ".dialog[aria-labelledby=export-album-title]";

export default {
  name: "check-export",
  title: "A project's version exported as a Capture One album",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    await d.settle();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok });
      console.log(JSON.stringify({ step, ok, got }));
    };
    const call = (cmd, args) => d.evaluate(invoke(cmd, args));
    const finish = (made) => {
      console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
      return made;
    };

    const status = await call("status");
    const catalog = status.catalog;
    if (!/\.cocatalogdb$/i.test(catalog) || /^c:[\\/]+c1_catalogs/i.test(catalog)) {
      check("the instance is on a copy of a catalog", false, catalog);
      return finish();
    }
    check("the catalog keeps an album's order", status.ordered_albums === true, status.compatibility);
    const db = () => new DatabaseSync(catalog, { readOnly: true });

    // Seven photos online, of seven images: five in the project, two to swap in later.
    const found = await call("query", { filter: { offline: false }, options: { sort: "Row", limit: 60 } });
    const con = db();
    const seen = new Set();
    const picked = [];
    for (const row of found.rows) {
      const photo = await call("photo", { row });
      if (!photo || photo.trashed) continue;
      const image = con.prepare("SELECT ZIMAGE AS i FROM ZVARIANT WHERE Z_PK = ?").get(Number(photo.id.ext))?.i;
      if (image === undefined || seen.has(image)) continue;
      seen.add(image);
      picked.push({ row, key: `${photo.id.source}\u001f${photo.id.ext}`, image });
      if (picked.length === 7) break;
    }
    con.close();
    check("seven photos of seven images", picked.length === 7, picked.length);
    if (picked.length < 7) return finish();

    const name = `Export check ${new Date().toISOString().slice(0, 19).replace("T", " ").replaceAll(":", ".")}`;
    const project = await call("project_create", { name });
    const version = project.current;
    let doc = (await call("project_doc", { version })).doc;
    await call("project_add_rows", { version, rows: picked.slice(0, 5).map((p) => p.row), to: { section: doc.sequence.sections[0].id, after: null }, scope: null });
    // A placeholder and a text between them: left out of the album.
    doc = (await call("project_doc", { version })).doc;
    const slots = doc.sequence.sections[0].slots;
    await call("project_edit", {
      version,
      ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: slots[1].id, slots: [
        { id: crypto.randomUUID(), kind: { type: "placeholder", kind: "wanted", label: "a portrait" }, note: "" },
        { id: crypto.randomUUID(), kind: { type: "text", text: "Part two" }, note: "" },
      ] }],
      label: "Placeholders",
      coalesce: null,
    });

    /** The album at `path` now, by the app's albums. */
    const albumAt = async (path) => (await call("collections")).find((c) => c.kind === "Album" && c.path === path);
    /** The album's order straight from the copy: its sort, and its member images by number. */
    const sqliteOrder = (path) => {
      const c = db();
      try {
        const album = c.prepare("SELECT Z_PK AS pk, ZSORTORDER AS sort FROM ZCOLLECTION WHERE ZNAME = ? ORDER BY Z_PK DESC LIMIT 1").get(path);
        if (!album) return null;
        const images = c
          .prepare(
            `SELECT DISTINCT v.ZIMAGE AS i, p.ZMANUALSORTINDEX AS n FROM ZVARIANTINCOLLECTION m JOIN ZVARIANT v ON v.Z_PK = m.ZVARIANT
             LEFT JOIN ZIMAGEINCOLLECTIONPROPERTIES p ON p.ZCOLLECTION = m.ZCOLLECTION AND p.ZIMAGE = v.ZIMAGE
             WHERE m.ZCOLLECTION = ? ORDER BY p.ZMANUALSORTINDEX`,
          )
          .all(album.pk);
        const stale = c.prepare(
          `SELECT COUNT(*) AS n FROM ZIMAGEINCOLLECTIONPROPERTIES p WHERE p.ZCOLLECTION = ? AND p.ZIMAGE NOT IN
             (SELECT v.ZIMAGE FROM ZVARIANTINCOLLECTION m JOIN ZVARIANT v ON v.Z_PK = m.ZVARIANT WHERE m.ZCOLLECTION = ?)`,
        ).get(album.pk, album.pk).n;
        return { sort: album.sort, images: images.map((r) => r.i), numbers: images.map((r) => r.n), stale };
      } finally {
        c.close();
      }
    };
    const menuItem = async (text) => {
      await d.waitFor(".menu[role=menu] button", text);
      await d.sleep(300);
      await d.click(".menu[role=menu] button", text);
      await d.sleep(300);
    };
    const openExport = async () => {
      await d.click("nav.tabs button", "Photos");
      await d.sleep(300);
      await d.evaluate(`localStorage.setItem("project", ${JSON.stringify(project.id)})`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .bar .pick b", name);
      await d.sleep(500);
      // The version's button opens the versions' cards; the open version's export is below them.
      await d.click(".projects .bar .pick.version");
      await d.waitFor(".pop[role=dialog] .thisv button", "Export to Capture One album");
      await d.sleep(300);
      await d.click(".pop[role=dialog] .thisv button", "Export to Capture One album");
      await d.waitFor(DIALOG, null);
    };
    const dialogText = () => d.evaluate(`document.querySelector(${JSON.stringify(DIALOG)})?.innerText ?? ""`);
    /** Writes the queue from the Write window, which the dialog's button opens. */
    const writeAll = async () => {
      await d.click(`${DIALOG} .buttons button`, "Write to");
      await d.waitFor(".dialog[aria-labelledby=write-title] .buttons .primary", "Write");
      await d.waitFor(null, null, { fn: `!document.querySelector(".dialog[aria-labelledby=write-title] .buttons .primary")?.disabled`, timeout: 30000 }).catch(() => {});
      const why = await d.evaluate(`document.querySelector(".dialog[aria-labelledby=write-title]")?.innerText ?? ""`);
      await d.click(".dialog[aria-labelledby=write-title] .buttons .primary", "Write");
      const ok = await d.waitFor(".dialog[aria-labelledby=write-title] .ok", "Written", { timeout: 120000 }).then(() => true, () => false);
      if (!ok) console.log(JSON.stringify({ write: why.slice(0, 600) }));
      await d.click(".dialog[aria-labelledby=write-title] .buttons .primary", "Done").catch(() => {});
      await d.sleep(1500);
      return ok;
    };

    // 1. To a new album, from the version menu.
    await openExport();
    await d.waitFor(`${DIALOG} .plan`, "5 photos");
    let text = await dialogText();
    check("the plan: five photos, all put in, the placeholder and text left out", /5 photos in this order, all put in/.test(text) && !/left out/.test(text.replace(/Placeholders and texts are left out/, "")), text);
    await d.evaluate(`(() => { const i = document.querySelector(${JSON.stringify(`${DIALOG} .new input`)}); i.focus(); i.select(); })()`);
    await d.type(name, 5);
    await d.sleep(800);
    await d.click(`${DIALOG} .buttons .primary`, "Export");
    await d.waitFor(DIALOG, "Queued for");
    text = await dialogText();
    check("queued, said so, with how to write it", /Queued for “.*”: 5 photos in this version's order, 5 put in/.test(text) && /Write to/.test(text), text);
    const queued = await call("collection_changes");
    check("the album and its order are in the queue", queued.some(([, label]) => /Put .* in order \(5 photos\)/.test(label)), queued.map(([, l]) => l));
    const wrote = await writeAll();
    check("written from the Write window", wrote, null);
    if (!wrote) {
      await call("project_delete", { id: project.id }).catch(() => {});
      return finish();
    }

    let album = await albumAt(name);
    const want1 = picked.slice(0, 5);
    let read = album ? await call("album_order", { album: album.id }) : null;
    check("the app reads the new album back in the version's order", !!read && read.manual && JSON.stringify(read.rows) === JSON.stringify(want1.map((p) => p.row)), { read, want: want1.map((p) => p.row) });
    let sq = sqliteOrder(name);
    check(
      "the copy's SQLite: sorted by hand, numbered 0..4 in that order",
      !!sq && sq.sort === "-" && JSON.stringify(sq.images) === JSON.stringify(want1.map((p) => p.image)) && JSON.stringify(sq.numbers) === "[0,1,2,3,4]" && sq.stale === 0,
      { sq, want: want1.map((p) => p.image) },
    );

    // 2. The last photo first, the second out and a new one in; exported again to the
    // album remembered, taking out the one no longer in the version.
    doc = (await call("project_doc", { version })).doc;
    const section = doc.sequence.sections[0];
    const photoSlots = section.slots.filter((s) => s.kind.type === "photo");
    const slotOf = (key) => photoSlots.find((s) => s.kind.chosen === key).id;
    await call("project_edit", {
      version,
      ops: [
        { op: "move_slots", ids: [slotOf(picked[4].key)], section: section.id, after: null },
        { op: "remove_slots", ids: [slotOf(picked[1].key)] },
      ],
      label: "Reorder",
      coalesce: null,
    });
    doc = (await call("project_doc", { version })).doc;
    const last = doc.sequence.sections[0].slots.at(-1).id;
    await call("project_add_rows", { version, rows: [picked[5].row], to: { section: section.id, after: last }, scope: null });
    // The fourth, in the album already, goes to the app's trash: left out of the export,
    // and left in the album (after the others), even with "take them out".
    await call("set_binned", { rows: [picked[3].row], binned: true });
    const want2 = [picked[4], picked[0], picked[2], picked[5], picked[3]];

    await openExport();
    await d.waitFor(`${DIALOG} .plan`, "in this order");
    text = await dialogText();
    const remembered = await d.evaluate(`document.querySelector(${JSON.stringify(`${DIALOG} input[value=remembered]`)})?.checked ?? false`);
    check("the album it went to last is chosen", remembered && text.includes(`the one it went to last: “${name}”`), text);
    check(
      "the plan: 1 put in, 3 there already, 1 left out (binned), 1 not in the version",
      /4 photos in this order: 1 put in, 3 there already/.test(text) && /1 photo left out/.test(text) && /1 photo in the album is not in this version/.test(text),
      text,
    );
    await d.click(`${DIALOG} label`, "take them out of the album");
    await d.click(`${DIALOG} .buttons .primary`, "Next");
    await d.waitFor(DIALOG, "Take 1 photo out of");
    check("taking out is asked first", (await dialogText()).includes(`Take 1 photo out of “${name}”?`), null);
    await d.click(`${DIALOG} .buttons .primary`, "Take them out");
    await d.waitFor(DIALOG, "Queued for");
    text = await dialogText();
    check("queued: 1 put in, 1 taken out", /4 photos in this version's order, 1 put in, 1 taken out/.test(text), text);
    check("written again", await writeAll(), null);

    album = await albumAt(name);
    read = album ? await call("album_order", { album: album.id }) : null;
    check("the app reads the new order, the photo taken out gone, the binned one kept after", !!read && read.manual && JSON.stringify(read.rows) === JSON.stringify(want2.map((p) => p.row)), { read, want: want2.map((p) => p.row) });
    sq = sqliteOrder(name);
    check(
      "the copy's SQLite: the new order, no row left for the photo taken out",
      !!sq && sq.sort === "-" && JSON.stringify(sq.images) === JSON.stringify(want2.map((p) => p.image)) && JSON.stringify(sq.numbers) === "[0,1,2,3,4]" && sq.stale === 0,
      { sq, want: want2.map((p) => p.image) },
    );
    const meta = (await call("project_get", { id: project.id })).versions[0].meta;
    check("the version remembers the album under the catalog's own id", meta.exports?.length === 1 && meta.exports[0].path === name && meta.exports[0].album === album?.id, meta.exports);

    await call("set_binned", { rows: [picked[3].row], binned: false }).catch(() => {});
    await call("project_delete", { id: project.id }).catch(() => {});
    await d.evaluate(`localStorage.removeItem("project")`);
    finish();
  },
};
