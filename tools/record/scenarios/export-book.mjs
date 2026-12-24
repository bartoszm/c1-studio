// A book on paper: Export… in a book's bar, *Print at home*, a booklet of two pages on a
// side of A4 (fold and staple): each sheet's front and back, the paper it takes, the edge
// to flip on and the steps after printing; then the PDF written. The save dialog is the
// system's, which a clip cannot show: the scenario answers it with <work>\zine\booklet.pdf.
// The project and its book are made off camera (see ../project.mjs) and deleted at the
// end; nothing is written to the catalog.
import fs from "node:fs";
import path from "node:path";
import { TAXIS, taxis, book, untaxis, room, unroom } from "../project.mjs";
import { SITE } from "./zine.mjs";

const PDF = path.join(path.dirname(SITE), "booklet.pdf");
const DIALOG = ".dialog[aria-labelledby=export-edition-title]";

export default {
  name: "export-book",
  title: "Projects: a book as a booklet to print at home",
  async run(d) {
    await d.reset();
    fs.mkdirSync(path.dirname(PDF), { recursive: true });
    fs.rmSync(PDF, { force: true });
    const p = await taxis(d);
    const edition = await book(d, p, "Zine");
    // Pages of several layouts, with no captions (the catalog's are long).
    await d.invoke("project_edition_act", {
      edition,
      actions: [{ action: "set_default_layout", layout: "varied_by_shape" }, { action: "set_captions", mode: "none" }],
      label: "Zine pages",
    });
    await d.evaluate(`localStorage.removeItem("export-edition"); localStorage.removeItem("export-photos:" + ${JSON.stringify(edition)});`);
    await room(d, { strip: false, name: TAXIS });
    await d.waitFor(".book .stage .spread [data-frame]", null);
    await d.settle();
    await d.evaluate(`(() => {
      if (window.__bookFetch) return;
      const real = (window.__bookFetch = window.fetch);
      window.fetch = function (url, ...rest) {
        if (/\\/project_edition_export_pick(\\?|$)/.test(String(url?.url ?? url)))
          return Promise.resolve(new Response(JSON.stringify(${JSON.stringify(PDF)}), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }));
        return real.call(this, url, ...rest);
      };
    })()`);
    try {
      await d.record(async () => {
        await d.caption("Export… writes a book as a PDF: to read on a screen, to print at home, or for a print shop");
        await d.sleep(1200);
        await d.click(".book button", "Export…");
        await d.waitFor(DIALOG, null);
        await d.sleep(1400);

        await d.caption("Print at home: on A4 on both sides, or as a booklet to fold and staple");
        await d.click(`${DIALOG} .goals label`, "Print at home");
        await d.sleep(1200);
        await d.click(`${DIALOG} label.option`, "Booklet, 2 pages on a side");
        await d.waitFor(`${DIALOG} .plan`, null);
        await d.sleep(2600);

        await d.caption("Each sheet's front and back, in the order that comes out right once folded");
        await d.sleep(1000);
        for (let i = 0; i < 3; i++) {
          await d.click(`${DIALOG} button[aria-label="Next sheet"]`);
          await d.sleep(1400);
        }

        await d.caption("The paper it takes, the edge to flip on, and the steps after printing");
        const steps = await d.evaluate(`!!document.querySelector(${JSON.stringify(`${DIALOG} details.steps[open]`)})`);
        if (!steps) await d.click(`${DIALOG} details.steps summary`, "After printing");
        await d.sleep(800);
        await d.evaluate(`document.querySelector(${JSON.stringify(`${DIALOG} details.steps`)})?.scrollIntoView({ block: "end", behavior: "smooth" })`);
        await d.sleep(2800);

        await d.caption("The PDF is made from the photos' large previews, or from final files in a folder");
        await d.click(`${DIALOG} .buttons .primary`, "Export…");
        await d.cut(() => d.waitFor(DIALOG, "Written:", { timeout: 600000 }), 1.5);
        await d.sleep(2600);
        await d.click(`${DIALOG} .buttons .primary`, "Close");
        await d.sleep(600);
      });
    } finally {
      await d.evaluate(`(() => { if (window.__bookFetch) { window.fetch = window.__bookFetch; delete window.__bookFetch; } })()`);
      await d.key("Escape");
      await untaxis(d);
      await unroom(d);
    }
  },
};
