// A project's versions: the cards under the version button, then Compare with a copy that
// went its own way, two of its changes ticked and brought over in one step, and one Ctrl+Z
// taking them back. The project and its copy are made off camera (see ../project.mjs) and
// deleted at the end; nothing is written to the catalog.
import { tokyo, untokyo, room, unroom } from "../project.mjs";

const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;

export default {
  name: "compare-versions",
  title: "Projects: versions and Compare",
  async run(d) {
    await d.reset();
    const p = await tokyo(d, { tiles: 96 });
    // "Tight edit", a copy of Version 1: two photos out, one moved into another chapter, one
    // other alternate shown, one photo in. Then Version 1 opened again.
    await d.evaluate(`(async () => {
      const inv = window.__TAURI_INTERNALS__.invoke;
      const f = await inv("project_fork", { version: ${JSON.stringify(p.version)}, name: "Tight edit", rev: null });
      const [arrival, streets, night] = ${JSON.stringify(p.sections)};
      const k = ${JSON.stringify(p.keys)};
      const ops = [
        { op: "remove_slots", ids: [arrival.slots[1], streets.slots[6]] },
        { op: "move_slots", ids: [night.slots[4]], section: arrival.id, after: arrival.slots[0] },
        { op: "choose", id: streets.slots[3], key: k[10] },
        { op: "insert_slots", section: night.id, after: night.slots[2], slots: [{ id: crypto.randomUUID(), kind: { type: "photo", stack: [k[24]], chosen: k[24] }, note: "" }] },
      ];
      await inv("project_edit", { version: f.version, ops, label: "Tighten", coalesce: null });
      await inv("project_update", { id: ${JSON.stringify(p.id)}, update: { version: { id: f.version, status: "review" } } });
      await inv("project_update", { id: ${JSON.stringify(p.id)}, update: { current: ${JSON.stringify(p.version)} } });
    })()`);
    await d.evaluate(`localStorage.removeItem("project-compare-tiles")`);
    await room(d, { strip: false });
    try {
      await d.record(async () => {
        await d.caption("The version button shows every version as a card, under the one it was made from");
        await d.click(".projects .bar .pick.version");
        await d.waitFor(".pop[role=dialog] .vmain", null);
        await d.sleep(3200);
        await d.key("Escape");
        await d.sleep(400);

        await d.caption("Compare shows two versions as strips, marking what the other added, removed, moved or changed");
        await d.click(".projects .bar .toggle", "Compare");
        await d.waitFor(".compare .head select", null);
        await d.waitFor(".compare li", null);
        await d.sleep(3200);

        await d.caption("Tick some of its changes and Apply selected: one step, which one Ctrl+Z takes back");
        const tags = await d.evaluate(`[...document.querySelectorAll(".compare li")].map((li) => li.querySelector(".tag")?.innerText.toLowerCase())`);
        for (const t of ["moved", "added"]) {
          const k = tags.indexOf(t);
          if (k < 0) continue;
          const b = await d.evaluate(BOX(".compare li input[type=checkbox]", k));
          await d.clickAt(b.x, b.y);
          await d.sleep(500);
        }
        await d.sleep(600);
        await d.click(".compare .apply .toggle", "Apply selected");
        await d.sleep(2600);
        await d.key("z", { modifiers: 2 });
        await d.sleep(2400);
      });
    } finally {
      await d.key("Escape");
      await untokyo(d);
      await d.evaluate(`localStorage.removeItem("project-tiles"); localStorage.removeItem("project-compare-tiles")`);
      await unroom(d);
    }
  },
};
