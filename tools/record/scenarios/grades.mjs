// Album grades: in an album of taxi photos, photos graded 1–5 ◆ with Alt+1–5 (green beside
// the stars), the Grade row under the Albums tree filtering by them, and Sort › Album grade.
// Grades are C1 Studio's own (library\grades.redb), never written to the catalog; the
// clip clears the ones it gave at the end.
const ALBUM = ["exhibitions", "taxi", "first selection"];
const SORT = 'header select[aria-label="Sort photos by"]';
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;

export default {
  name: "grades",
  title: "Album grades",
  async run(d) {
    await d.reset();
    await d.settle();
    const cell = async (k, modifiers = 0) => {
      const at = await d.evaluate(BOX(".cell", k));
      await d.clickAt(at.x, at.y, modifiers ? { modifiers } : undefined);
      await d.sleep(350);
    };
    const grade = async (g) => {
      await d.key(String(g), { modifiers: 1 });
      await d.sleep(900);
    };
    let album = null;
    try {
      await d.record(async () => {
        await d.caption("Besides the rating, a photo can have a grade of 1 to 5 ◆ within one album");
        // The groups opened by their chevrons, the album shown by its name.
        for (const [k, name] of ALBUM.entries()) {
          const last = k === ALBUM.length - 1;
          const at = await d.evaluate(`(() => { const n = [...document.querySelectorAll("aside .albums-section [role=treeitem]")].find((t) => t.querySelector(".name")?.textContent.trim() === ${JSON.stringify(name)}); const b = n?.querySelector(${JSON.stringify(last ? ".label" : ".chev")}); if (!b) return null; if (!${last} && b.getAttribute("aria-label") !== "Expand") return "open"; b.scrollIntoView({ block: "nearest" }); const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
          if (at === null) throw new Error("no album " + name);
          if (at !== "open") await d.clickAt(at.x, at.y);
          await d.sleep(700);
        }
        await d.settle();
        album = await d.evaluate(`(async () => (await window.__TAURI_INTERNALS__.invoke("collections")).find((c) => c.path === ${JSON.stringify(ALBUM.join(" / "))})?.id ?? null)()`);
        await d.sleep(1200);

        await d.caption("Alt+1–5 grades the picked photos in the album shown: green, beside the stars");
        await cell(13);
        await grade(5);
        await cell(2);
        await grade(3);
        await cell(16);
        await cell(18, 2);
        await cell(21, 2);
        await grade(4);
        await cell(7);
        await grade(2);
        await d.sleep(1200);

        await d.caption("The Grade row under the Albums tree filters by it");
        await d.click("aside .grade-row button", /^≥?◆◆◆◆(?!◆)/);
        await d.sleep(2200);
        await d.click("aside .grade-row button", /^≥?◆◆◆◆(?!◆)/);
        await d.sleep(900);

        await d.caption("Sort › Album grade puts the best of the album first; Ctrl+Z undoes a grade");
        await d.choose(SORT, "grade");
        await d.sleep(800);
        await d.settle();
        await d.sleep(2400);
      });
    } finally {
      await d.key("Escape");
      // The grades the clip gave are taken off again.
      if (album) {
        await d.evaluate(`(async () => {
          const inv = window.__TAURI_INTERNALS__.invoke;
          const rows = (await inv("query", { filter: { collections: [${JSON.stringify(album)}] }, options: { limit: 500 } }).catch(() => ({ rows: [] }))).rows;
          if (rows.length) await inv("set_album_grades", { album: ${JSON.stringify(album)}, grades: rows.map((r) => [r, null]) }).catch(() => {});
        })()`);
      }
      await d.choose(SORT, "date");
      await d.reset();
    }
  },
};
