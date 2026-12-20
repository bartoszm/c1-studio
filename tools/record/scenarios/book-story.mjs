// A book follows its story with changes of its own: the Story and book tabs, the story
// strip under the spreads (a drag moves a slot in the story, with Alt in this book only),
// a text page and a page left out from a page's menu, and the "changes vs story" list with
// Apply to story. The project and its two books are made off camera (see ../project.mjs)
// and deleted at the end; nothing is written to the catalog.
import { tokyo, book, layout, untokyo, room, unroom } from "../project.mjs";

const BOX = (selector, k = 0) =>
  `(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${k}]; if (!e) return null; e.scrollIntoView({ block: "nearest", inline: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, right: r.right }; })()`;
const TILE = (k) => BOX(".projects .story-strip [data-slot]", k);

export default {
  name: "book-story",
  title: "Projects: a book and its story",
  async run(d) {
    await d.reset();
    const p = await tokyo(d);
    await book(d, p, "Hardcover");
    const edition = await book(d, p, "Zine");
    await room(d, { strip: false });
    await d.waitFor(".projects .story-strip [data-slot]", null);
    await d.settle();
    /** A photo frame of the spread shown, on the left page or the right. */
    const photoOn = async (side) => {
      const l = await layout(d, edition);
      const cur = await d.evaluate(`document.querySelector(".book .strip .mini.on")?.dataset.spread ?? null`);
      const s = l.book.spreads.find((x) => x.id === cur);
      const f = s?.frames.find((x) => x.content.type === "slot" && (side === "left" ? x.rect.x < 1 : x.rect.x >= 1));
      return f && `.book .stage .spread [data-frame="${f.id}"]`;
    };
    const menuItem = async (text) => {
      await d.waitFor(".menu[role=menu] button", text);
      await d.sleep(500);
      await d.click(".menu[role=menu] button", text);
    };
    try {
      await d.record(async () => {
        await d.caption("The story and each of its books are tabs; under a book, the story strip");
        await d.sleep(2600);

        await d.caption("A drag in the strip changes the story: every book follows");
        let a = await d.evaluate(TILE(4));
        let b = await d.evaluate(TILE(1));
        await d.dragDrop(a.x, a.y, b.left + 3, b.y, { ms: 450 });
        await d.sleep(1700);

        await d.caption("With Alt held, it changes this book only: marked ↔, and counted on its tab");
        a = await d.evaluate(TILE(9));
        b = await d.evaluate(TILE(7));
        await d.dragDrop(a.x, a.y, b.left + 3, b.y, { ms: 450, modifiers: 1 });
        await d.sleep(2000);

        await d.caption("A page's menu adds the book's own pages, breaks, and pages left out of this book");
        // Leave out first: Insert text page shows the new page and starts typing in it.
        let f = await photoOn("left");
        await d.rightClick(f);
        await menuItem("Leave out of this book");
        await d.sleep(1800);
        f = await photoOn("right");
        await d.rightClick(f);
        await menuItem("Insert text page after");
        await d.sleep(1500);
        await d.key("Escape");
        await d.sleep(500);

        await d.caption("“changes vs story” lists them: Apply to story makes one the story's, Follow story drops it");
        await d.click(".book .top .chip.removed");
        await d.waitFor(".menu[role=menu] button", "Apply to story");
        await d.sleep(2400);
        await d.click(".menu[role=menu] button", "Apply to story");
        await d.sleep(2200);
      });
    } finally {
      await d.key("Escape");
      await untokyo(d);
      await unroom(d);
    }
  },
};
