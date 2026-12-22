// Page layouts in a book: the layout bar gives a page a layout of its own (more frames pull
// the next photos in), Book setup › Default layout lays out the other pages, and pages
// picked across spreads get one layout in one step. The project and its book are made off
// camera (see ../project.mjs) and deleted at the end; nothing is written to the catalog.
import { tokyo, book, layout, untokyo, room, unroom } from "../project.mjs";

export default {
  name: "layouts",
  title: "Projects: page layouts in a book",
  async run(d) {
    await d.reset();
    const p = await tokyo(d);
    const edition = await book(d, p, "Zine");
    await room(d, { strip: false });
    await d.waitFor(".book .stage .spread [data-frame]", null);
    await d.settle();
    const spreads = async () => (await layout(d, edition)).book.spreads;
    const show = async (id) => {
      await d.evaluate(`document.querySelector('.book .strip .mini[data-spread="${id}"]')?.scrollIntoView({ inline: "nearest" })`);
      await d.click(`.book .strip .mini[data-spread="${id}"]`);
      await d.sleep(900);
    };
    const page = async (side) => {
      const r = await d.evaluate(`(() => { const r = document.querySelector(".book .stage .spread").getBoundingClientRect(); return { left: r.left, top: r.top, w: r.width, h: r.height }; })()`);
      return [r.left + r.w * (side ? 0.75 : 0.25), r.top + r.h * 0.5];
    };
    let s = await spreads();
    const at = s.findIndex((x) => !x.cover && x.template[0] === "whole" && x.template[1] === "whole");
    try {
      await d.record(async () => {
        await d.caption("The layout bar gives the page shown a layout of its own");
        await show(s[at].id);
        await d.sleep(800);
        await d.click(".book .templates .seg button", "right");
        await d.sleep(400);
        await d.click(".book .templates .tp", "2 tall");
        await d.sleep(1200);
        await d.caption("A layout with more frames pulls in the next photos; the status line says what moved");
        await d.sleep(1200);
        await d.click(".book .templates .seg button", "left");
        await d.sleep(400);
        await d.click(".book .templates .tp", "Full (bleed)");
        await d.sleep(2000);

        await d.caption("Book setup › Default layout lays out every other page: Whole photo, Margin, Full bleed, Window or Varied");
        await d.click(".book .top button", "Book setup");
        await d.waitFor(".book .settings .seg button", "Varied");
        await d.sleep(900);
        await d.click(".book .settings .seg button", "Varied");
        await d.sleep(2000);
        await d.click(".book .settings .buttons button", "Done");
        await d.sleep(600);

        await d.caption("Ctrl+click and Shift+click pick pages across spreads: one layout for them all, in one step");
        s = await spreads();
        const free = (i) => i >= 0 && i < s.length && !s[i].pinned && !s[i].cover && s[i].template[0] !== "spread" && s[i].sides.every((x) => x.key != null && x.slots.length >= 1);
        const first = s.findIndex((x, i) => i > at && free(i) && free(i + 1) && free(i + 2));
        await show(s[first].id);
        await d.click(".book .templates .seg button", "left");
        await d.sleep(300);
        await d.clickAt(...(await page(1)), { modifiers: 2 });
        await d.sleep(700);
        await show(s[first + 2].id);
        await d.clickAt(...(await page(1)), { modifiers: 8 });
        await d.sleep(1200);
        await d.click(".book .templates .tp", "Window");
        await d.sleep(2600);
      });
    } finally {
      await d.key("Escape");
      await untokyo(d);
      await unroom(d);
    }
  },
};
