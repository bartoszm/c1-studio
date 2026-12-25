// Text in a book: Book setup › Text styles sets the chapter titles' font (found by a
// search in the font list), bold and capitals, and page numbers at the head counted from 11;
// a caption's box is sized by its corner and grows to fit its words; the text tool puts a text on
// a page, snapped to the page's centre; dragged too near the trim it is outlined in orange
// and the bar says why. The project and its book are made off camera (see ../project.mjs)
// and deleted at the end; nothing is written to the catalog (the caption is the book's own).
import { TAXIS, taxis, book, layout, untaxis, room, unroom } from "../project.mjs";

const BOX = (selector) =>
  `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, left: r.left, top: r.top, w: r.width, h: r.height }; })()`;
const FONTS = ["Bahnschrift", "Segoe UI", "Arial"];
const CAPTION = "Red taxis wait by the ferry pier for the first boat of the morning, their drivers reading the papers.";

export default {
  name: "book-text",
  title: "Projects: text in a book",
  async run(d) {
    await d.reset();
    const p = await taxis(d);
    const edition = await book(d, p, "Zine");
    let s = (await layout(d, edition)).book.spreads;
    // A short caption of the book's own on the first photo with one (the catalog's are long).
    const capSpread = s.findIndex((x) => !x.cover && x.frames.some((f) => f.content.type === "caption"));
    const cap = s[capSpread].frames.find((f) => f.content.type === "caption");
    await d.invoke("project_edition_act", { edition, actions: [{ action: "set_captions", mode: "typed" }, { action: "set_caption", slot: cap.content.slot, text: "Red taxis by the ferry pier" }], label: "Captions" });
    await room(d, { strip: false, name: TAXIS });
    await d.waitFor(".book .stage .spread [data-frame]", null);
    await d.settle();
    // Focus: only the book and its strip, so the spread is large enough to read its texts.
    await d.press("button", /^Focus$/);
    await d.sleep(1200);
    await d.settle();
    s = (await layout(d, edition)).book.spreads;
    const show = async (id) => {
      await d.evaluate(`document.querySelector('.book .strip .mini[data-spread="${id}"]')?.scrollIntoView({ inline: "nearest" })`);
      await d.click(`.book .strip .mini[data-spread="${id}"]`);
      await d.sleep(900);
    };
    const titled = s.find((x) => x.frames.some((f) => f.content.type === "section") && x.folios.some(Boolean)) ?? s.find((x) => x.frames.some((f) => f.content.type === "section"));
    const font = await d.evaluate(`(async () => { const all = (await window.__TAURI_INTERNALS__.invoke("fonts")).map((f) => f.name ?? f); return ${JSON.stringify(FONTS)}.find((n) => all.includes(n)) ?? null; })()`);
    try {
      await d.record(async () => {
        await d.caption("Book setup › Text styles sets the look of each kind of text");
        await show(titled.id);
        await d.click(".book .tools button", "Book setup");
        await d.waitFor(".settings button", "Text styles");
        await d.sleep(500);
        await d.click(".settings button", "Text styles");
        await d.waitFor('[role="dialog"][aria-label="Text styles"]', null);
        await d.sleep(700);
        await d.click(".ts .kind", "Chapter titles");
        await d.sleep(800);

        await d.caption("The font list: the book's fonts first, then faces made for books, serif, sans serif…");
        await d.click(".ts .fp .current");
        await d.waitFor(".ts .fp .find", null);
        await d.sleep(1800);
        if (font) {
          await d.type(font.slice(0, 5).toLowerCase(), 120);
          await d.sleep(900);
          const first = await d.evaluate(`document.querySelector(".ts .fp .opt.on")?.textContent.trim()`);
          if (first !== font) await d.click(".ts .fp .opt", font);
          else await d.key("Enter");
        } else await d.key("Escape");
        await d.sleep(1000);

        await d.caption("Bold, italic, capitals, letter spacing, and a box behind the words");
        await d.click('.ts [title="Bold"]');
        await d.sleep(700);
        await d.click('.ts [title^="In capitals"]');
        await d.sleep(1400);

        await d.caption("Page numbers: at the foot or the head, counted from any number");
        await d.click(".ts .kind", "Page numbers");
        await d.sleep(700);
        await d.click(".ts .seg button", "Head");
        await d.sleep(900);
        const first = await d.evaluate(BOX(".ts input.num[title^='The number the book']"));
        await d.clickAt(first.x, first.y);
        await d.key("a", { modifiers: 2 });
        await d.type("11", 150);
        await d.key("Tab");
        await d.sleep(1400);
        await d.click(".ts .buttons button", "Close");
        await d.click(".book .settings .buttons button", "Done");
        await d.sleep(600);

        await d.caption("A caption's box is sized by its corners, and grows to fit its words");
        await show(s[capSpread].id);
        const sel = `.book .spread .capf[data-frame="${cap.id}"]`;
        await d.click(`${sel} .grip`);
        await d.sleep(600);
        const se = await d.evaluate(BOX(`${sel} .handle[data-handle="se"]`));
        if (se) await d.drag(se.x, se.y, se.x + 70, se.y - 1, { ms: 700 });
        await d.sleep(800);
        const words = await d.evaluate(BOX(`${sel} .words`));
        await d.clickAt(words.x, words.y);
        await d.key("a", { modifiers: 2 });
        await d.type(CAPTION, 25);
        await d.key("Enter");
        await d.sleep(1600);

        await d.caption("Text (T): click where it goes and type");
        const at = s.findIndex((x, i) => i > capSpread && x.pages[0] != null && x.template[0] !== "spread" && x.frames.some((f) => f.key));
        await show(s[at].id);
        await d.click(".book .templates button", "left");
        await d.sleep(400);
        await d.click(".book .texttool");
        await d.waitFor(".book .stage .tool", null);
        await d.clickAt(...(await d.evaluate(`(() => { const r = document.querySelector(".book .stage .spread").getBoundingClientRect(); return [r.left + r.width * 0.06, r.top + r.height * 0.1]; })()`)));
        await d.sleep(400);
        await d.type("Kowloon, 6 a.m.", 70);
        await d.key("Enter");
        await d.sleep(600);
        await d.caption("Box puts a light box behind its words, so they read over the photo");
        await d.waitFor(".textbar", null);
        await d.click(".textbar button", "Off");
        await d.sleep(1200);
        await d.caption("Dragged, a text snaps to the page's centre and to other frames");
        const fr = (await layout(d, edition)).book.spreads[at].frames.find((f) => f.content.type === "text" && f.content.added);
        const tsel = `.book .spread [data-frame="${fr.id}"]`;
        const spread = await d.evaluate(BOX(".book .stage .spread"));
        let box = await d.evaluate(BOX(tsel));
        await d.click(tsel);
        // Its centre to 1 mm right of the page's centre, and a little up: it snaps on.
        const fmt = (await layout(d, edition)).book.format;
        const dx = ((0.5 + 1 / fmt.width - (fr.rect.x + fr.rect.w / 2)) * spread.w) / 2;
        await d.drag(box.x, box.y, box.x + dx, box.y - spread.h * 0.18, { ms: 1200 });
        await d.sleep(1400);

        await d.caption("Too near the trim, a text is outlined in orange, and the bar says why");
        box = await d.evaluate(BOX(tsel));
        await d.drag(box.x, box.y, spread.left + box.w / 2 + spread.w * 0.004, box.y, { ms: 1000 });
        await d.sleep(500);
        await d.click(tsel);
        await d.sleep(2600);
      });
    } finally {
      // The first Esc lets the frame go, the second leaves Focus.
      await d.key("Escape");
      await d.sleep(200);
      await d.key("Escape");
      await untaxis(d);
      await unroom(d);
    }
  },
};
