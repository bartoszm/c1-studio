// A book of a project's version: its spreads and the strip of them, a page's layout, a
// frame moved and resized (snapping), two photos swapped by Alt+drag, a photo cropped in
// its frame, a caption typed in its own frame, and another format. The project and its
// book are made off camera (see ../project.mjs) and deleted at the end; nothing is written
// to the catalog (a caption typed in a book stays the book's until Save to C1).
import { tokyo, book, layout, untokyo, room, unroom } from "../project.mjs";

const BOX = (selector) =>
  `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right, top: r.top, bottom: r.bottom }; })()`;
const FRAME = (id, inner = "") => BOX(`.book .spread [data-frame="${id}"]${inner ? " " + inner : ""}`);

export default {
  name: "book",
  title: "Projects: a book's spreads",
  async run(d) {
    await d.reset();
    const p = await tokyo(d);
    const edition = await book(d, p, "Zine");
    await room(d, { strip: false });
    await d.waitFor(".book .stage .spread [data-frame]", null);
    await d.settle();
    let l = await layout(d, edition);
    // The first spread with a photo on each page, both Whole photo.
    const at = l.book.spreads.findIndex((s) => !s.cover && s.template[0] === "whole" && s.template[1] === "whole");
    const sid = l.book.spreads[at].id;
    const photos = (s) => s.frames.filter((f) => f.content.type === "slot");
    try {
      await d.record(async () => {
        await d.caption("A book lays the story out in spreads, each chapter opening with its title");
        await d.sleep(1800);
        await d.click(`.book .strip .mini[data-spread="${sid}"]`);
        await d.sleep(1200);

        await d.caption("A page gets a layout of its own; a frame moves and resizes by a drag, snapping to margins and frames");
        await d.click(".book .templates .seg button", "left");
        await d.sleep(300);
        await d.click(".book .templates .tp", "Window");
        await d.sleep(1200);
        l = await layout(d, edition);
        let s = l.book.spreads.find((x) => x.id === sid);
        const left = photos(s).find((f) => f.rect.x < 1);
        let f = await d.evaluate(FRAME(left.id));
        await d.clickAt(f.x, f.y);
        await d.sleep(300);
        await d.drag(f.x, f.y, f.x + 26, f.y - 30, { ms: 450 });
        await d.sleep(800);
        const se = await d.evaluate(FRAME(left.id, `[data-handle="se"]`));
        if (se) await d.drag(se.x, se.y, se.x + 30, se.y + 34, { ms: 420 });
        await d.sleep(1200);

        await d.caption("Alt and a drag onto another photo swaps the two");
        l = await layout(d, edition);
        s = l.book.spreads.find((x) => x.id === sid);
        const right = photos(s).find((x) => x.rect.x >= 1);
        f = await d.evaluate(FRAME(left.id));
        const g = await d.evaluate(FRAME(right.id));
        await d.drag(f.x, f.y, g.x, g.y, { ms: 450, modifiers: 1 });
        await d.sleep(1200);

        await d.caption("A double-click crops a photo in its frame: drag it, zoom by a corner or the wheel, Enter keeps it");
        const r = await d.evaluate(FRAME(right.id));
        await d.clickAt(r.x, r.y);
        await d.send("Input.dispatchMouseEvent", { type: "mousePressed", x: r.x, y: r.y, button: "left", clickCount: 2 });
        await d.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: r.x, y: r.y, button: "left", clickCount: 2 });
        await d.sleep(900);
        const corner = await d.evaluate(FRAME(right.id, `[data-corner="se"]`));
        if (corner) await d.drag(corner.x, corner.y, corner.x + 40, corner.y + 30, { ms: 400 });
        await d.sleep(400);
        await d.drag(r.x, r.y, r.x - 24, r.y - 12, { ms: 400 });
        await d.sleep(900);
        await d.key("Enter");
        await d.sleep(900);

        await d.caption("Each photo's caption is a frame of its own: Capture One's caption until you type another");
        const cap = s.frames.find((x) => x.content.type === "caption" && x.content.slot === right.content.slot) ?? s.frames.find((x) => x.content.type === "caption");
        const w = await d.evaluate(FRAME(cap.id, ".words"));
        await d.clickAt(w.x, w.y);
        await d.sleep(400);
        await d.key("a", { modifiers: 2 });
        await d.type("Shinjuku, two in the morning", 35);
        await d.key("Enter");
        await d.sleep(1200);

        await d.caption("Format… sets the page size, bleed and margins; spreads changed by hand are marked to look at again");
        await d.click(".book .top button", "Book setup");
        await d.click(".book .settings button", "Format…");
        await d.waitFor(".book .format .presets button", "30×30");
        await d.sleep(700);
        await d.click(".book .format .presets button", "30×30");
        await d.sleep(700);
        await d.click(".book .format button", "Apply");
        await d.sleep(1200);
        await d.caption("Preview hides editing marks. Turn spreads with the arrow keys and press Esc to edit again.");
        await d.click(".book .tools button", /^Preview$/);
        await d.sleep(1400);
        await d.key("ArrowRight");
        await d.sleep(1400);
        await d.key("Escape");
        await d.sleep(2400);
      });
    } finally {
      await d.key("Escape");
      await untokyo(d);
      await unroom(d);
    }
  },
};
