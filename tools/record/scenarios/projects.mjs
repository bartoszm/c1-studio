// The Projects tab: a photo story in chapters, photos dragged in from the grid, a tile
// moved, a photo stacked onto another as its alternate, `]` and `[` between them, the
// pool's marks and *unused only*, the zoom, the pool widened with bigger photos, and a pool
// photo in the viewer. (Not the counter's strip: in a chapter's
// last row the chapter's content-visibility clips it.) The project is made off camera (see
// ../project.mjs) and deleted at the end; nothing is written to the catalog.
import { tokyo, untokyo, room, unroom } from "../project.mjs";

const BOX = (selector) =>
  `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom }; })()`;

export default {
  name: "projects",
  title: "Projects: a story in order",
  async run(d) {
    await d.reset();
    const p = await tokyo(d, { tiles: 100 });
    await room(d);
    const tile = (id) => d.evaluate(BOX(`.projects .board [data-slot="${id}"]`));
    const [arrival, streets] = p.sections.map((s) => s.slots);
    try {
      await d.record(async () => {
        await d.caption("A project puts photos in order: chapters of slots, Project photos beside them");
        await d.sleep(2300);

        await d.caption("Drag photos in from the grid under it, or from Project photos");
        const cell = await d.evaluate(BOX(".cell:nth-child(5)")) ?? (await d.evaluate(BOX(".cell")));
        let a = await tile(streets[1]);
        let b = await tile(streets[2]);
        await d.dragDrop(cell.x, cell.y, (a.right + b.left) / 2, a.y, { ms: 500 });
        await d.sleep(1300);

        await d.caption("Drag tiles to move them: the drop goes between the two nearest");
        a = await tile(arrival[6]);
        b = await tile(arrival[2]);
        let c = await tile(arrival[3]);
        await d.dragDrop(a.x, a.y, (b.right + c.left) / 2, b.y, { ms: 450 });
        await d.sleep(1300);

        await d.caption("Hold still on a photo to stack another onto it, as an alternate");
        a = await tile(streets[5]);
        b = await tile(streets[0]);
        await d.dragDrop(a.x, a.y, b.x, b.y, { ms: 450, hold: 1000 });
        await d.sleep(1200);

        await d.caption("The tile counts its photos: ] and [ switch the one shown");
        b = await tile(streets[0]);
        await d.clickAt(b.x, b.y + 10);
        await d.sleep(400);
        await d.key("]");
        await d.sleep(1100);
        await d.key("[");
        await d.sleep(900);

        await d.caption("Choose Unused in Story to see which project photos are still available");
        await d.click(".projects .pool label.unused");
        await d.sleep(1900);
        await d.click(".projects .pool label.unused");
        await d.sleep(500);

        await d.caption("Zoom (Ctrl+wheel, Ctrl+plus) up to one photo as big as the board; Fit shows the whole story");
        const range = await d.evaluate(`(() => { const r = document.querySelector(".projects .bar input[type=range]"); const b = r.getBoundingClientRect(); const f = (r.value - r.min) / (r.max - r.min); return { x: b.left + 7 + f * (b.width - 14), y: b.y + b.height / 2, right: b.right - 4 }; })()`);
        await d.drag(range.x, range.y, range.x + 0.5 * (range.right - range.x), range.y, { ms: 900 });
        await d.sleep(1600);
        await d.click(".projects .bar button", /^Fit$/);
        await d.sleep(1500);

        await d.caption("Drag the pool's edge to widen it; + and − set 1 to 5 photos per row");
        const edge = await d.evaluate(BOX(".pool .edge"));
        await d.drag(edge.x, edge.y, edge.x - 260, edge.y, { ms: 900 });
        await d.sleep(900);
        await d.click(".pool .per button[aria-label='Bigger photos']");
        await d.sleep(1500);

        await d.caption("Enter opens a pool photo in the viewer; ← → step through the pool");
        const item = await d.evaluate(BOX(".pool .item"));
        await d.clickAt(item.x, item.y);
        await d.sleep(400);
        await d.key("Enter");
        await d.sleep(1500);
        await d.key("ArrowRight");
        await d.sleep(1200);
        await d.key("Escape");
        await d.sleep(900);
      });
    } finally {
      await d.key("Escape");
      await untokyo(d);
      await d.evaluate(`localStorage.removeItem("project-tiles")`);
      await d.evaluate(`(() => { localStorage.removeItem("project-pool-width"); localStorage.removeItem("project-pool-cols"); })()`);
      await unroom(d);
    }
  },
};
