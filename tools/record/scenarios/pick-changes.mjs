// Bring back part of a past state: in a version's History, a checkpoint looked at, then
// Pick changes… opens Compare with that state as B; two photos taken out since are ticked
// and brought back as one step, the rest of the version kept as it is now. The project and
// its sessions are made off camera (see ../project.mjs; sessions end after a short pause
// here, 20 minutes in use) and deleted at the end; nothing is written to the catalog.
import { TAXIS, taxis, untaxis, room, unroom, GAP } from "../project.mjs";

const ROW = (text) =>
  `(() => { const r = [...document.querySelectorAll(".history [role=treeitem]")].find((x) => x.innerText.includes(${JSON.stringify(text)})); if (!r) return null; r.scrollIntoView({ block: "nearest" }); const b = r.getBoundingClientRect(); return { x: b.x + 90, y: b.y + 14 }; })()`;
const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`;

export default {
  name: "pick-changes",
  title: "Projects: bring back part of a past state",
  async run(d) {
    await d.reset();
    const p = await taxis(d);
    // Two more sessions: a move and a checkpoint, "Before the printer"; then photos taken
    // out, one moved and another alternate shown.
    await d.evaluate(`localStorage.setItem("history-gap-ms", "${GAP}"); localStorage.setItem("project-tiles", "96")`);
    const edit = (ops, label) =>
      d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_edit", { version: ${JSON.stringify(p.version)}, ops: ${JSON.stringify(ops)}, label: ${JSON.stringify(label)}, coalesce: null })`);
    const pause = () => d.sleep(GAP + 700);
    const [day, kerbs, night] = p.sections.map((s) => s.slots);
    const [s1, s2, s3] = p.sections.map((s) => s.id);
    await pause();
    await edit([{ op: "move_slots", ids: [day[4]], section: s1, after: day[0] }], "Move 05");
    await edit([{ op: "move_slots", ids: [night[7]], section: s3, after: night[1] }], "Move 24");
    const head = await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_history", { version: ${JSON.stringify(p.version)} }).then((h) => h.head.rev)`);
    await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_name_revision", { version: ${JSON.stringify(p.version)}, rev: ${head}, name: "Before the printer" })`);
    await pause();
    const doc = (await d.invoke("project_doc", { version: p.version })).doc;
    const stack = doc.sequence.sections[0].slots.find((s) => s.id === day[2]).kind.stack;
    await edit([{ op: "remove_slots", ids: [kerbs[3]] }], "Remove 12");
    await edit([{ op: "remove_slots", ids: [night[4]] }], "Remove 21");
    await edit([{ op: "move_slots", ids: [kerbs[0]], section: s2, after: kerbs[6] }], "Move 09");
    await edit([{ op: "choose", id: day[2], key: stack[1] }], "Show another alternate");
    await edit([{ op: "remove_slots", ids: [day[7]] }], "Remove 08");
    await d.evaluate(`localStorage.removeItem("project-versions")`);
    await room(d, { strip: false, name: TAXIS });
    if (await d.evaluate(`!!document.querySelector(".history")`)) await d.press(".projects .bar .toggle", "History");
    try {
      await d.record(async () => {
        await d.caption("History: a version's work in sessions, with its checkpoints");
        await d.click(".projects .bar .toggle", "History");
        await d.waitFor(".history [role=treeitem].made", null);
        await d.sleep(2200);

        await d.caption("A checkpoint looked at shows the version as it was then, marked against now");
        const cp = await d.evaluate(ROW("Before the printer"));
        await d.clickAt(cp.x, cp.y);
        await d.waitFor(".projects .past", null);
        await d.sleep(2600);

        await d.caption("Pick changes… compares it with now: what it had that the version has not now is listed");
        await d.click(".projects .past button", "Pick changes");
        await d.waitFor(".compare li", null);
        await d.sleep(3000);

        await d.caption("Tick the ones to bring back: one step, which one Ctrl+Z takes back; the rest stays as it is now");
        const tags = await d.evaluate(`[...document.querySelectorAll(".compare li")].map((li) => li.innerText.toLowerCase())`);
        let ticked = 0;
        for (let k = 0; k < tags.length && ticked < 2; k++) {
          if (!/removed|added|taken out|gone|in b/.test(tags[k])) continue;
          const b = await d.evaluate(BOX(".compare li input[type=checkbox]", k));
          if (!b) continue;
          await d.clickAt(b.x, b.y);
          await d.sleep(600);
          ticked++;
        }
        await d.sleep(800);
        await d.click(".compare .apply .toggle", "Apply selected");
        await d.sleep(3000);
      });
    } finally {
      await d.key("Escape");
      await untaxis(d);
      await d.evaluate(`localStorage.removeItem("history-gap-ms"); localStorage.removeItem("project-tiles"); localStorage.removeItem("project-versions"); localStorage.removeItem("project-compare-tiles")`);
      await unroom(d);
    }
  },
};
