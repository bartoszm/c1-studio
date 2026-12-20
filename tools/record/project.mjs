// The project the Projects clips show: "Tokyo after dark", the 42 five-star photos of a
// "tokyo" search in three chapters, a few slots holding alternates. Made through the
// app's own calls, off camera, in the recording instance's library only; `tokyo()` deletes
// an earlier one first, so each clip starts from the same project.

/** The project's name, and its photos by their place among the 42 (oldest first). */
export const NAME = "Tokyo after dark";
const CHAPTERS = [
  { title: "Arrival", note: "Narita to Shinjuku", slots: [0, 1, [6, 7], 4, 13, 23, 33] },
  { title: "Streets", note: "", slots: [2, 14, 15, [8, 10], 16, 22, 26, 36] },
  { title: "Night rain", note: "", slots: [20, 25, 19, 17, 28, 29, [40, 41]] },
];

/**
 * Makes the project afresh and opens it in the Projects tab (the tab itself is not
 * clicked). `chapters` (default all three) takes fewer; `tiles` sets the storyboard's
 * tile size (px).
 */
export async function tokyo(d, { chapters = CHAPTERS.length, tiles = null } = {}) {
  const made = await d.evaluate(`(async () => {
    const inv = window.__TAURI_INTERNALS__.invoke;
    for (const p of await inv("project_list")) if (p.meta.name === ${JSON.stringify(NAME)}) await inv("project_delete", { id: p.id });
    const rows = (await inv("query", { filter: { text: "tokyo", rating: { Values: { min: 5 } } }, options: { limit: 42, sort: "Date" } })).rows;
    const p = await inv("project_create", { name: ${JSON.stringify(NAME)} });
    await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
    const doc = (await inv("project_doc", { version: p.current })).doc;
    const keys = doc.pool.map((e) => e.photo.key);
    const slot = (n) => {
      const stack = (Array.isArray(n) ? n : [n]).map((k) => keys[k]);
      return { id: crypto.randomUUID(), kind: { type: "photo", stack, chosen: stack[0] }, note: "" };
    };
    const chapters = ${JSON.stringify(CHAPTERS.slice(0, chapters))};
    const ops = [];
    const sections = [];
    let after = null;
    chapters.forEach((c, i) => {
      const id = i === 0 ? doc.sequence.sections[0].id : crypto.randomUUID();
      if (i === 0) ops.push({ op: "rename_section", id, title: c.title });
      else ops.push({ op: "add_section", id, title: c.title, after });
      if (c.note) ops.push({ op: "note_section", id, note: c.note });
      const slots = c.slots.map(slot);
      ops.push({ op: "insert_slots", section: id, after: null, slots });
      sections.push({ id, slots: slots.map((s) => s.id) });
      after = id;
    });
    await inv("project_edit", { version: p.current, ops, label: "Lay out the story", coalesce: null });
    localStorage.setItem("project", p.id);
    localStorage.setItem("project-tab:" + p.id, "story");
    ${tiles ? `localStorage.setItem("project-tiles", "${tiles}");` : ""}
    return { id: p.id, version: p.current, keys, sections };
  })()`);
  return made;
}

/** How long a pause ends a History session while the clips' sessions are made (the app
 *  takes 20 minutes); `untokyo` takes it away. */
export const GAP = 1500;

/**
 * Three more sessions of work on `p` (from `tokyo`), each a few edits made through the
 * app's calls, with pauses longer than `GAP` between them; the first ends on a checkpoint,
 * "First cut". Takes about ten seconds.
 */
export async function sessions(d, p) {
  await d.evaluate(`localStorage.setItem("history-gap-ms", "${GAP}")`);
  const [arrival, streets, night] = p.sections.map((s) => s.slots);
  const k = p.keys;
  const slot = (key) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [key], chosen: key }, note: "" });
  const edit = (ops, label) =>
    d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_edit", { version: ${JSON.stringify(p.version)}, ops: ${JSON.stringify(ops)}, label: ${JSON.stringify(label)}, coalesce: null })`);
  const pause = () => d.sleep(GAP + 700);
  const [s1, s2, s3] = p.sections.map((s) => s.id);
  await pause();
  await edit([{ op: "move_slots", ids: [arrival[6]], section: s1, after: arrival[2] }], "Move 07");
  await edit([{ op: "insert_slots", section: s2, after: streets[2], slots: [slot(k[3])] }], "Add a photo");
  await edit([{ op: "choose", id: streets[3], key: k[10] }], "Show another alternate");
  await edit([{ op: "move_slots", ids: [night[0]], section: s3, after: night[3] }], "Move 17");
  const head = await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_history", { version: ${JSON.stringify(p.version)} }).then((h) => h.head.rev)`);
  if (typeof head === "number") await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_name_revision", { version: ${JSON.stringify(p.version)}, rev: ${head}, name: "First cut" })`);
  await pause();
  await edit([{ op: "remove_slots", ids: [streets[6]] }], "Remove 15");
  const morning = crypto.randomUUID();
  await edit([{ op: "add_section", id: morning, title: "Morning", after: s3 }], "New chapter");
  await edit([{ op: "insert_slots", section: morning, after: null, slots: [k[30], k[34], k[35]].map(slot) }], "Add 3 photos");
  await pause();
  await edit([{ op: "move_slots", ids: [streets[0]], section: s2, after: streets[4] }], "Move 08");
  await edit([{ op: "choose", id: arrival[2], key: k[7] }], "Show another alternate");
  await edit([{ op: "remove_slots", ids: [night[5]] }], "Remove 21");
  return { morning };
}

/** A book of `p`'s version, its tab the one the project opens on; its id. */
export const book = (d, p, name = "Zine") =>
  d.evaluate(`(async () => {
    const e = await window.__TAURI_INTERNALS__.invoke("project_edition_create", { id: ${JSON.stringify(p.id)}, name: ${JSON.stringify(name)}, version: null });
    const id = e.edition;
    localStorage.setItem("project-tab:" + ${JSON.stringify(p.id)}, id);
    return id;
  })()`);

/** The book's layout as the app reads it. */
export const layout = (d, edition) => d.invoke("project_edition_layout", { edition });

/** Deletes the clips' project. */
export const untokyo = (d) =>
  d.evaluate(`(async () => {
    const inv = window.__TAURI_INTERNALS__.invoke;
    for (const p of await inv("project_list")) if (p.meta.name.startsWith(${JSON.stringify(NAME)})) await inv("project_delete", { id: p.id });
    localStorage.removeItem("project");
    localStorage.removeItem("history-gap-ms");
  })()`);

/** The Projects tab with room to work: the details panel off, the sidebar hidden, and the
 *  grid under the sequence narrowed to "tokyo", four stars and up (the candidates), or with
 *  `strip: false`, the grid hidden and nothing filtered. */
export async function room(d, { strip = true, name = NAME } = {}) {
  await d.reset();
  await unroom(d);
  if (strip) await d.evaluate(`localStorage.removeItem("project-strip-off")`);
  else await d.evaluate(`localStorage.setItem("project-strip-off", "1")`);
  // With no strip, no filter either: its bar would only take room.
  if (strip) {
    await d.click("input.search");
    await d.type("tokyo", 0);
    await d.key("Enter");
    await d.key("Escape");
    await d.sleep(600);
    await d.press("aside button.facet", /^★★★★\s/);
  }
  await d.press("header button.toggle", /^Details$/);
  await d.press("nav.tabs button", "Projects");
  await d.waitFor(".projects .bar .pick", name);
  if (await sidebar(d)) await d.press("header button[aria-label=Sidebar]");
  await d.sleep(800);
  await d.settle();
}

const sidebar = (d) => d.evaluate(`(() => { const e = document.querySelector(".app > aside"); return !!e && e.getClientRects().length > 0; })()`);

/** Back as `room` found it: the sidebar and the photo strip on (reset() turns the details
 *  panel on). */
export async function unroom(d) {
  if (await d.evaluate("!!document.querySelector('header.canvas')")) await d.press("nav.tabs button", "Photos");
  await d.evaluate(`localStorage.removeItem("project-strip-off")`);
  if (!(await sidebar(d))) await d.press("header button[aria-label=Sidebar]");
}

/** The project the 0.14 clips (walls, zine) show: "Hong Kong taxis", the four- and
 *  five-star photos of a "hong kong taxi" search in the pool, 24 of them in three
 *  chapters, by file name (a name's first variant), a few slots holding alternates. */
export const TAXIS = "Hong Kong taxis";
const TAXI_CHAPTERS = [
  { title: "Street level", note: "Kowloon and Central by day", slots: ["DSCF1175_1", "untitled-0863", ["DSCF8680_1", "DSCF8685_1"], "DSCF6601", "DSCF6219", "DSCF8935", "DSCF9270_1", "DSCF9729_1"] },
  { title: "Kerbs and garages", note: "", slots: ["DSCF7370", "DSCF7469", "DSCF8890_1", "DSCF0240_1", "DSCF7403", "DSCF9666_1", "DSCF3370_1", "R0016058"] },
  { title: "Night shift", note: "", slots: ["untitled-0281", "hk-0110", "DSCF7874", ["DSCF8518", "DSCF8522"], "DSCF1683_1", "DSCF2400_1", "DSCF0243", "DSCF3706_1"] },
];

/** Makes "Hong Kong taxis" afresh and opens it in the Projects tab, as `tokyo` does. */
export async function taxis(d) {
  return d.evaluate(`(async () => {
    const inv = window.__TAURI_INTERNALS__.invoke;
    for (const p of await inv("project_list")) if (p.meta.name === ${JSON.stringify(TAXIS)}) await inv("project_delete", { id: p.id });
    const rows = (await inv("query", { filter: { text: "hong kong taxi", rating: { Values: { min: 4 } } }, options: { limit: 200, sort: "Date" } })).rows;
    const p = await inv("project_create", { name: ${JSON.stringify(TAXIS)} });
    await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
    const doc = (await inv("project_doc", { version: p.current })).doc;
    const byName = new Map();
    for (const e of doc.pool) {
      const name = e.photo.name.replace(/\\.[^.]+$/, "");
      if (!byName.has(name)) byName.set(name, e.photo.key);
    }
    const key = (n) => { const k = byName.get(n); if (!k) throw new Error("no photo " + n); return k; };
    const slot = (n) => {
      const stack = (Array.isArray(n) ? n : [n]).map(key);
      return { id: crypto.randomUUID(), kind: { type: "photo", stack, chosen: stack[0] }, note: "" };
    };
    const chapters = ${JSON.stringify(TAXI_CHAPTERS)};
    const ops = [];
    const sections = [];
    let after = null;
    chapters.forEach((c, i) => {
      const id = i === 0 ? doc.sequence.sections[0].id : crypto.randomUUID();
      if (i === 0) ops.push({ op: "rename_section", id, title: c.title });
      else ops.push({ op: "add_section", id, title: c.title, after });
      if (c.note) ops.push({ op: "note_section", id, note: c.note });
      const slots = c.slots.map(slot);
      ops.push({ op: "insert_slots", section: id, after: null, slots });
      sections.push({ id, slots: slots.map((s) => s.id) });
      after = id;
    });
    await inv("project_edit", { version: p.current, ops, label: "Lay out the story", coalesce: null });
    localStorage.setItem("project", p.id);
    localStorage.setItem("project-tab:" + p.id, "story");
    return { id: p.id, version: p.current, sections };
  })()`);
}

/** Deletes "Hong Kong taxis". */
export const untaxis = (d) =>
  d.evaluate(`(async () => {
    const inv = window.__TAURI_INTERNALS__.invoke;
    for (const p of await inv("project_list")) if (p.meta.name === ${JSON.stringify(TAXIS)}) await inv("project_delete", { id: p.id });
    localStorage.removeItem("project");
  })()`);
