// A zine on paper (#191). Makes a project of 6 photos and a zine of it with a cover, and
// checks the Export window: On paper asks where it is printed, each place starts with its own
// paper, cover, edge and marks and remembers what was changed, the sheets shown start with the cover
// when it is apart. Then writes the booklets, past the file dialog, to look at. The project
// made is taken away at the end. Expected: every step ok and "ALL OK".
// Leaves $env:TEMP\c1-print-*.png and, in $env:TEMP\c1-print, the PDFs.
//
// usage: node tools/record/drive.mjs tools/record/checks/zine-print.mjs --port 9239
import fs from "node:fs";

export default {
  name: "check-zine-print",
  title: "A zine on paper",
  async run(d) {
    await d.waitFor("nav.tabs button", "Photos", { timeout: 900000 });
    const results = [];
    const check = (step, ok, got) => {
      results.push(!!ok);
      console.log(JSON.stringify({ step, ok: !!ok, got: ok ? undefined : got }));
    };
    const when = async (expr, timeout = 6000) => {
      const until = Date.now() + timeout;
      for (;;) {
        const v = await d.evaluate(expr);
        if (v || Date.now() > until) return v;
        await d.sleep(60);
      }
    };
    const out = process.env.TEMP + "\\c1-print";
    fs.rmSync(out, { recursive: true, force: true });
    fs.mkdirSync(out);
    const kept = await d.evaluate(`JSON.stringify(["project", "export-edition"].map((k) => [k, localStorage.getItem(k)]))`);
    let project = null;
    try {
      // The catalog can still be opening when the window is up.
      await when(`window.__TAURI_INTERNALS__.invoke("query", { filter: {}, options: { limit: 1, offset: 0 } }).then((r) => r.rows.length > 0, () => false)`, 120000);
      project = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const p = await inv("project_create", { name: "Check print " + new Date().toISOString().slice(0, 19) });
        const rows = (await inv("query", { filter: {}, options: { limit: 40, offset: 0 } })).rows;
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const { doc } = await inv("project_doc", { version: p.current });
        const slots = doc.pool.slice(0, 16).map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [{ op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots }] });
        localStorage.setItem("project", p.id);
        // As kept by a version with no places: the printer at home printed to the edge.
        localStorage.setItem("export-edition", JSON.stringify({ goal: "home", home: "booklet", clearEdge: false }));
        return p.id;
      })()`);
      await d.evaluate("location.reload()");
      await d.sleep(1500);
      await d.waitFor("nav.tabs button", "Projects", { timeout: 120000 });
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm .kinds button", "Zine");
      await d.type("Taxis", 10);
      await d.click(".confirm .kinds button", "Zine");
      await when(`document.querySelector('.confirm [aria-label="Cover"] .on')?.textContent === "On"`);
      await d.click(".confirm .buttons button", "Create");
      await when(`document.querySelectorAll(".book .strip .mini").length > 3`);
      const edition = (await d.invoke("project_editions", { id: project }))[0].id;

      await d.click(".book button", "Export…");
      const summary = () => d.evaluate(`document.querySelector(".dialog .edge summary")?.textContent.trim()`);
      const says = (text) => when(`document.querySelector(".dialog .edge summary")?.textContent.trim() === ${JSON.stringify("Details: " + text)}`);
      const sheet = (text) => when(`document.querySelector(".dialog .step span")?.textContent.trim() === ${JSON.stringify(text)}`);
      const plan = () => d.evaluate(`document.querySelector(".dialog .plan")?.textContent`);
      check("the edge chosen before there were places is the home printer's", await says("A4, full size, cover on the same paper"), await summary());
      check("the booklet is on A4, its cover the first sheet", await sheet("Sheet 1 of 5"), await plan());
      await d.settle();
      await d.shot(process.env.TEMP + "\\c1-print-home.png");
      await d.click(".dialog .places label", "Copy shop");
      check("a copy shop starts with SRA3 and the cover apart", await says("SRA3, full size, cut marks, 120 g/m², cover in its own file"), await summary());
      check("the cover's own sheet is shown first", await sheet("Cover"), await plan());
      check("the paper is counted", /4 sheets of SRA3, and 1 for the cover/.test(await plan()), await plan());
      await d.click(".dialog .edge summary");
      await d.settle();
      await d.shot(process.env.TEMP + "\\c1-print-shop.png");
      const trims = () => when(`document.querySelectorAll(".dialog .sheets line.trim").length === 16`);
      check("the corners are marked on both sides", await trims(), await d.evaluate(`document.querySelectorAll(".dialog .sheets line.trim").length`));
      const last = () => d.evaluate(`[...document.querySelectorAll(".dialog .steps li")].pop()?.textContent.trim()`);
      check("trimming is the last step", /^Trim the three/.test(await last()), await last());
      await d.choose(".dialog .edge select", "a3");
      check("another paper is taken", await says("A3, full size, cut marks, 120 g/m², cover in its own file"), await summary());
      await d.click(".dialog .places label", "Home printer");
      await says("A4, full size, cover on the same paper");
      await d.click(".dialog .places label", "Copy shop");
      check("each place keeps its own", await says("A3, full size, cut marks, 120 g/m², cover in its own file"), await summary());
      await d.click('.dialog [aria-label="Pages on the paper"] label', "One page on each side");
      check("only a booklet asks about the cover", await says("A3, full size, cut marks"), await summary());
      await d.click('.dialog [aria-label="Pages on the paper"] label', "4 pages on a side");
      check("four on a side, the cover still apart", (await says("A3, full size, cut marks, 120 g/m², cover in its own file")) && (await sheet("Cover")), await summary());
      const warned = () => when(`/no room for cut marks/.test(document.querySelector(".dialog .warn")?.textContent ?? "")`);
      check("no room for marks is said", await warned(), await d.evaluate(`document.querySelector(".dialog .warn")?.textContent`));
      await d.settle();
      await d.shot(process.env.TEMP + "\\c1-print-four.png");
      await d.key("Escape");

      const base = { format: "pdf", form: "folder", bleed: false, folios: true, marks: false, creep: null, blanks: "end" };
      const cut = { marks: true, creep: 170 };
      const write = (name, preset) => d.invoke("project_edition_export", { edition, preset: { ...base, ...preset }, finals: null, path: `${out}\\${name}.pdf` });
      const home = await write("home", { layout: "booklet", paper: "a4", clear_edge: true, cover_apart: false });
      const shop = await write("shop", { ...cut, layout: "booklet", paper: "sra3", clear_edge: false, cover_apart: true });
      const four = await write("four", { ...cut, layout: "booklet_four", paper: "sra3", clear_edge: false, cover_apart: true });
      check("one file at home, two for a copy shop", !home.cover && shop.cover?.endsWith("shop cover.pdf") && four.cover, [home, shop, four]);
      check("all are there and nothing else", fs.readdirSync(out).length === 5, fs.readdirSync(out));
      fs.rmSync(`${out}\\four.pdf`);
      const asked = { edition, preset: { ...base, layout: "booklet", paper: "sra3", clear_edge: false, cover_apart: true }, finals: null, path: `${out}\\four.pdf` };
      const refused = await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_edition_export", ${JSON.stringify(asked)}).then(() => "", (e) => String(e))`);
      check("a cover's file nobody was asked about is not replaced", /four cover\.pdf/.test(refused ?? "") && !fs.existsSync(`${out}\\four.pdf`), refused);
      fs.rmSync(`${out}\\four cover.pdf`);
      await write("four", { ...cut, layout: "booklet_four", paper: "sra3", clear_edge: false, cover_apart: true });
    } finally {
      if (project) await d.invoke("project_delete", { id: project }).catch((e) => console.log("left behind:", project, String(e)));
      await d.evaluate(`${kept}.forEach(([k, v]) => (v == null ? localStorage.removeItem(k) : localStorage.setItem(k, v))); location.reload()`);
    }
    console.log(results.every(Boolean) ? "ALL OK" : "FAILED");
  },
};
