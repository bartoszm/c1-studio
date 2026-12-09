// A version's History: its sessions of work, a checkpoint looked at (read-only, marked
// against now, then what the session itself changed), restored as a new step and taken
// back with Ctrl+Z, and a checkpoint saved. The project and its sessions are made off
// camera (see ../project.mjs; sessions end after a short pause here, 20 minutes in use)
// and deleted at the end; nothing is written to the catalog.
import { tokyo, sessions, untokyo, room, unroom } from "../project.mjs";

const ROW = (text) =>
  `(() => { const r = [...document.querySelectorAll(".history [role=treeitem]")].find((x) => x.innerText.includes(${JSON.stringify(text)})); if (!r) return null; r.scrollIntoView({ block: "nearest" }); const b = r.getBoundingClientRect(); return { x: b.x + 90, y: b.y + 14 }; })()`;

export default {
  name: "versions",
  title: "Projects: a version's History",
  async run(d) {
    await d.reset();
    const p = await tokyo(d, { tiles: 96 });
    await sessions(d, p);
    await d.evaluate(`localStorage.removeItem("project-versions")`);
    await room(d, { strip: false });
    if (await d.evaluate(`!!document.querySelector(".history")`)) await d.press(".projects .bar .toggle", "History");
    try {
      await d.record(async () => {
        await d.caption("History shows a version's work as sessions: when, and what each changed in the end");
        await d.click(".projects .bar .toggle", "History");
        await d.waitFor(".history [role=treeitem].made", null);
        await d.sleep(3200);

        await d.caption("Click one to see the version as it was then, read-only, marked against now");
        const cp = await d.evaluate(ROW("First cut"));
        await d.clickAt(cp.x, cp.y);
        await d.waitFor(".projects .past", null);
        await d.sleep(3000);

        await d.caption("Within this session: what the session itself changed");
        await d.click(".projects .past .seg button", "Within this");
        await d.sleep(2600);

        await d.caption("Restore this is a new step at the top: nothing is lost, and one Ctrl+Z takes it back");
        await d.click(".projects .past button", "Restore this");
        await d.sleep(2600);
        // The keys go to the board: a tile picked first.
        await d.click(`.projects .board [data-slot="${p.sections[0].slots[0]}"]`);
        await d.sleep(300);
        await d.key("z", { modifiers: 2 });
        await d.sleep(2200);

        await d.caption("Save checkpoint… names the state the version is in");
        await d.click(".history .save", "Save checkpoint");
        await d.waitFor(".confirm", null);
        await d.sleep(400);
        await d.key("a", { modifiers: 2 });
        await d.type("Before the printer", 70);
        await d.sleep(400);
        await d.key("Enter");
        await d.sleep(2600);
      });
    } finally {
      await d.key("Escape");
      await untokyo(d);
      await d.evaluate(`localStorage.removeItem("project-tiles"); localStorage.removeItem("project-versions")`);
      await unroom(d);
    }
  },
};
