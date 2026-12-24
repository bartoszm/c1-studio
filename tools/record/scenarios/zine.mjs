// A book as an online zine: Export… in a book's bar, *Online*, a folder to put on a site,
// a title and a rights line, what a link shows (More for the link…), and the export. The
// folder picker is the system's, which a clip cannot show: the scenario answers it with
// <work>\zine\site (emptied first). `zine.browser.mjs` then pages through what was written,
// in a browser. The project and its book are made off camera (see ../project.mjs) and
// deleted at the end; nothing is written to the catalog.
import fs from "node:fs";
import path from "node:path";
import { TAXIS, taxis as tokyo, book, untaxis as untokyo, room, unroom } from "../project.mjs";

/** Where the zine goes: the browser part reads it from here. */
export const SITE = path.join(process.env.C1_RECORD_WORK ?? path.join(process.env.TEMP ?? ".", "c1studio-record"), "zine", "site");

const DIALOG = ".dialog[aria-labelledby=export-edition-title]";

export default {
  name: "zine",
  title: "Projects: a book as an online zine",
  async run(d) {
    await d.reset();
    fs.rmSync(SITE, { recursive: true, force: true });
    fs.mkdirSync(SITE, { recursive: true });
    const p = await tokyo(d);
    const edition = await book(d, p, "Zine");
    // Pages of several layouts, and short captions of the book's own (the catalog's are long).
    const [arrival, streets, night] = p.sections.map((s) => s.slots);
    const words = [
      [arrival[0], "The crossing"], [arrival[1], "Behind the tram"], [arrival[3], "The morning shift"], [arrival[5], "Waiting for a fare"],
      [streets[0], "In the workshop"], [streets[1], "The mechanic"], [streets[2], "Not going anywhere"], [streets[7], "At the petrol station"],
      [night[0], "Neon"], [night[2], "Red streaks"], [night[4], "Crossing at night"], [night[6], "The wholesale market"],
    ];
    await d.invoke("project_edition_act", {
      edition,
      actions: [{ action: "set_default_layout", layout: "varied_by_shape" }, { action: "set_captions", mode: "typed" }, ...words.map(([slot, text]) => ({ action: "set_caption", slot, text }))],
      label: "Zine pages",
    });
    await d.evaluate(`localStorage.removeItem("export-edition"); localStorage.removeItem("export-photos:" + ${JSON.stringify(edition)});`);
    await room(d, { strip: false, name: TAXIS });
    await d.waitFor(".book .stage .spread [data-frame]", null);
    await d.settle();
    // The system's folder picker answered with the site folder, at the IPC (Tauri's invoke
    // cannot be replaced); every other call as it is.
    await d.evaluate(`(() => {
      if (window.__zineFetch) return;
      const real = (window.__zineFetch = window.fetch);
      window.fetch = function (url, ...rest) {
        if (/\\/project_edition_export_pick_zine(\\?|$)/.test(String(url?.url ?? url)))
          return Promise.resolve(new Response(JSON.stringify(${JSON.stringify(SITE)}), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }));
        return real.call(this, url, ...rest);
      };
    })()`);
    try {
      await d.record(async () => {
        await d.caption("A book of the project, laid out in spreads");
        await d.sleep(1600);
        await d.click(".book .strip .mini", null);
        await d.sleep(300);
        for (let i = 0; i < 3; i++) {
          await d.key("ArrowRight");
          await d.sleep(700);
        }
        await d.settle();

        await d.caption("Export… › Online writes it as a web page to page through in a browser");
        await d.click(".book button", "Export…");
        await d.waitFor(DIALOG, null);
        await d.sleep(900);
        await d.click(`${DIALOG} .goals label`, "Online");
        await d.waitFor(`${DIALOG} .share`, null);
        await d.sleep(1200);

        await d.caption("A folder to put on a site, or one file to send with the pictures inside");
        await d.click(`${DIALOG} label.option`, "One file to send");
        await d.sleep(1100);
        await d.click(`${DIALOG} label.option`, "A folder to put on a site");
        await d.sleep(900);

        await d.caption("A title and a rights line; More for the link… has what a link to it shows");
        await d.click(`${DIALOG} .share label.field`, "Title");
        await d.key("a", { modifiers: 2 });
        await d.type("Red cabs, Hong Kong", 45);
        await d.sleep(300);
        await d.click(`${DIALOG} .share label.field`, "Rights");
        await d.key("a", { modifiers: 2 });
        await d.type("© 2026 Bartosz Michalik", 40);
        await d.sleep(500);
        await d.click(`${DIALOG} .share summary`, "More for the link");
        await d.sleep(900);
        await d.click(`${DIALOG} .share label.field`, "Description");
        await d.key("a", { modifiers: 2 });
        await d.type("Hong Kong taxis, by day and by night", 30);
        await d.sleep(600);
        const pics = await d.evaluate(`document.querySelectorAll(${JSON.stringify(`${DIALOG} .pictures button`)}).length`);
        if (pics > 2) {
          const at = await d.evaluate(`(() => { const r = document.querySelectorAll(${JSON.stringify(`${DIALOG} .pictures button`)})[2].getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
          await d.clickAt(at.x, at.y);
        }
        await d.sleep(1600);
        await d.click(`${DIALOG} .share summary`, "More for the link");
        await d.sleep(500);

        await d.caption("Each photo is cut to what its page shows, without location or camera data");
        await d.click(`${DIALOG} .buttons .primary`, "Export…");
        await d.cut(() => d.waitFor(DIALOG, "Written:", { timeout: 600000 }), 1.5);
        await d.sleep(2600);
        await d.click(`${DIALOG} .buttons .primary`, "Close");
        await d.sleep(600);
      });
    } finally {
      await d.evaluate(`(() => { if (window.__zineFetch) { window.fetch = window.__zineFetch; delete window.__zineFetch; } })()`);
      await d.key("Escape");
      await untokyo(d);
      await unroom(d);
    }
  },
};
