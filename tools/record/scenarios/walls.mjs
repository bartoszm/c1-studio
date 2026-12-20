// Walls for an exhibition: + Walls hangs the story on the walls of a room (a chapter starts
// a wall, prints with no room are listed), walls are added and the story flows onto them,
// a wall is hung in rows, picked prints get a bigger frame from the library, a print is
// dragged (it snaps to the centre line) and the Dimensions and the print list are shown.
// `flow(d, { long: true })` is the longer film of the same (the `exhibition` scenario):
// it also sets the hang, makes a frame, adjusts a print's mat, trades two prints and steps
// through the walls one at a time. The project is made off camera (see ../project.mjs)
// and deleted at the end; nothing is written to the catalog.
import { TAXIS, taxis as tokyo, untaxis as untokyo, room, unroom } from "../project.mjs";

const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;
const PRINT = (slot) => BOX(`.walls-ed .wall [data-slot="${slot}"]`);
const ROOM = `["walls-one-wall", "walls-dims", "walls-fit-marks", "project-pool-off"].forEach((k) => localStorage.removeItem(k))`;

export async function flow(d, { long = false } = {}) {
  await d.reset();
  await d.evaluate(ROOM);
  const p = await tokyo(d);
  // The pool folded to its rail: the wall drawn bigger.
  await d.evaluate(`localStorage.setItem("project-pool-off", "1")`);
  await room(d, { strip: false, name: TAXIS });
  let edition = null;
  const lay = async () => (await d.invoke("project_edition_layout", { edition })).walls;
  const idle = async () => {
    await d.sleep(500);
    await d.settle();
  };
  const item = async (text) => {
    await d.waitFor(".menu button", text);
    await d.sleep(350);
    await d.click(".menu button", text);
  };
  const clickPrint = async (slot, modifiers = 0) => {
    const at = await d.evaluate(PRINT(slot));
    await d.clickAt(at.x, at.y, modifiers ? { modifiers } : undefined);
    await d.sleep(350);
  };
  const roomWall = async (k) => {
    const at = await d.evaluate(BOX(".walls-ed .room .rwall", k));
    await d.clickAt(at.x, at.y);
    await idle();
  };
  const layoutTo = async (name) => {
    await d.click(".walls-ed .ebar button.toggle", "▾");
    await item(name);
    await idle();
  };
  const typeIn = (label, v) =>
    d.evaluate(`(() => { const el = document.querySelector('.walls-ed .panel.frames input[aria-label="${label}"]'); el.value = ${JSON.stringify(v)}; el.dispatchEvent(new Event("input", { bubbles: true })); })()`);

  try {
    await d.record(async () => {
      await d.caption("+ Walls hangs the version's story on the walls of a room, drawn to scale");
      await d.sleep(1600);
      await d.click(".projects .edition-tabs .add", "+ Walls");
      await d.waitFor(".confirm", null);
      await d.sleep(500);
      await d.key("a", { modifiers: 2 });
      await d.type("Red cabs, gallery", 45);
      await d.sleep(400);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".walls-ed .wall [data-slot]").length > 0`, timeout: 15000 });
      edition = (await d.invoke("project_editions", { id: p.id })).find((e) => e.kind === "walls")?.id;
      await idle();
      await d.sleep(1800);

      await d.caption("The story flows across the walls; prints with no room are listed, with the reason");
      await d.click(".walls-ed .top .chip.out", "without a wall");
      await d.sleep(2600);
      await item("Add a wall at the end");
      await idle();
      await d.sleep(800);
      await d.caption("+ Wall at end adds space after the last wall. Each chapter starts on a new wall.");
      await d.click(".walls-ed .room .radd", "+ Wall");
      await idle();
      await d.sleep(1800);

      await d.caption("A wall hangs its prints in one row, in rows, a grid, with even gaps or symmetrically");
      await roomWall(0);
      await layoutTo("Rows");
      await d.sleep(1800);
      let hung = await lay();

      if (long) {
        await d.caption("Room settings ▾: the centre line above the floor, the room kept clear, the show's frame");
        await d.click(".walls-ed .top button", "Room settings");
        await d.waitFor('.walls-ed .panel[aria-label="Room settings"]', null);
        await d.sleep(3200);
        await d.click('.walls-ed .panel[aria-label="Room settings"] button', "Cancel");
        await d.sleep(600);
      }

      await d.caption("Every print takes the show's frame, or another: Ctrl+click picks several, Frame ▾ frames them at once");
      const w0 = hung.walls[0].prints;
      await clickPrint(w0[0].slot);
      await clickPrint(w0[2].slot, 2);
      await d.sleep(500);
      await d.click(".walls-ed .pbar button", "Frame");
      await d.sleep(900);
      await item("70×100, mat 5");
      await idle();
      await d.sleep(1800);
      await d.key("Escape");

      if (long) {
        await d.caption("Frames ▾ edits the show's frames and your library of frames, shared by every show");
        await d.click(".walls-ed .top button", "Frames");
        await d.waitFor('.walls-ed .panel.frames section[aria-label="Library frames"] .item', null);
        await d.sleep(1500);
        await d.click('.walls-ed .panel.frames section[aria-label="Library frames"] button', "New frame");
        await d.waitFor(".walls-ed .panel.frames .editor", null);
        await d.sleep(600);
        await typeIn("Frame name", "Square oak 50");
        await typeIn("Frame width, cm", "50");
        await typeIn("Frame height, cm", "50");
        await typeIn("Mat, cm", "6");
        await d.sleep(1200);
        await d.click(".walls-ed .panel.frames .editor button", "Add");
        await d.sleep(1500);
        await d.click(".walls-ed .panel.frames button", "Close");
        await d.sleep(500);
        hung = await lay();
        await clickPrint(hung.walls[0].prints[4].slot);
        await d.click(".walls-ed .pbar button", "Frame");
        await d.sleep(700);
        await item("Square oak 50");
        await idle();
        await d.sleep(1400);

        await d.caption("Adjust makes part of a frame a print's own (a mat, a size, fit or fill), without a new frame");
        await d.click(".walls-ed .pbar button", "Adjust");
        await d.waitFor('.walls-ed [aria-label="Adjust framing"]', null);
        await d.sleep(900);
        const mat = await d.evaluate(BOX('.walls-ed [aria-label="Adjust framing"] input[aria-label="Mat, cm"]'));
        await d.clickAt(mat.x, mat.y);
        await d.key("a", { modifiers: 2 });
        await d.type("8", 120);
        await d.key("Enter");
        await idle();
        await d.sleep(1600);
        await d.evaluate(`document.querySelector('.walls-ed [aria-label="Adjust framing"] button[aria-label="Close"]')?.click()`);
        await d.key("Escape");
        await d.sleep(500);
      }

      await d.caption("Drag a print: it snaps to the centre line and the other prints, and the wall keeps it there");
      hung = await lay();
      // The last print of the top row, out into the room on its right.
      const top = hung.walls[0].prints.filter((x) => x.frame.y <= hung.walls[0].prints[0].frame.y + 1);
      const mover = top[top.length - 1];
      const at = await d.evaluate(PRINT(mover.slot));
      await d.clickAt(at.x, at.y);
      await d.sleep(300);
      await d.drag(at.x, at.y, at.x + 44, at.y + 5, { ms: 700 });
      await idle();
      await d.sleep(1600);

      if (long) {
        await d.caption("Alt and a drag onto another print trades their places; Apply to story makes the order the story's");
        hung = await lay();
        const [a, b] = [hung.walls[0].prints[3], hung.walls[0].prints[4]];
        const [pa, pb] = [await d.evaluate(PRINT(a.slot)), await d.evaluate(PRINT(b.slot))];
        await d.drag(pa.x, pa.y, pb.x, pb.y, { ms: 600, modifiers: 1 });
        await idle();
        await d.sleep(1200);
        await d.click(".walls-ed .top .chip.removed", null);
        await d.sleep(1800);
        await d.key("Escape");
        await d.sleep(500);
      }

      await d.caption("Dimensions: the wall's size, the centre line, the room kept clear, the picked print's distances");
      await d.click(".walls-ed .top button", "View");
      await item("Dimensions");
      await clickPrint(mover.slot);
      await d.sleep(2600);

      if (long) {
        await d.caption("One wall at a time: ← → step through the room");
        await d.click(".walls-ed .top button", "View");
        await item("One wall");
        await idle();
        await d.sleep(900);
        for (let i = 0; i < 3; i++) {
          await d.click('.walls-ed button[aria-label="Wall after"]');
          await idle();
          await d.sleep(1100);
        }
        await d.click(".walls-ed .top button", "View");
        await item("Room");
        await idle();
      }

      await d.caption("Zoom in with Ctrl + wheel, then drag the empty wall to inspect the prints");
      const stage = await d.evaluate(BOX(".walls-ed .stage"));
      await d.wheel(stage.x, stage.y, -550, { steps: 12, modifiers: 2 });
      await d.waitFor(".walls-ed .stage.zoomed");
      await d.sleep(700);
      const x = stage.left + stage.w * 0.18;
      await d.drag(x, stage.bottom - 45, x - 100, stage.top + 45, { ms: 1100 });
      await d.sleep(1500);
      await d.click(".walls-ed .top button", "View");
      await item("Fit wall");
      await d.sleep(800);

      await d.caption("The print list says what to frame, and copies it for a spreadsheet");
      await d.click(".walls-ed .top button", "Print list");
      await d.waitFor(".walls-ed .panel.list", null);
      await d.sleep(3200);
      await d.click(".walls-ed .panel.list button", "Close");
      await d.sleep(800);
    });
  } finally {
    await d.key("Escape");
    await d.evaluate(ROOM);
    if (long) {
      // The frame the film made goes out of the library again.
      await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const lib = await inv("library_get");
        for (const f of lib.frames) if (f.name === "Square oak 50") await inv("library_remove_frame", { id: f.id }).catch(() => {});
      })()`);
    }
    await untokyo(d);
    await unroom(d);
  }
}

export default {
  name: "walls",
  title: "Projects: walls for an exhibition",
  run: (d) => flow(d),
};
