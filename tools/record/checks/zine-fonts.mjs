// Fonts carried by the online zine (PR G of text in a book). Makes a project of 6 photos and
// a book of it, sets its chapter titles in Segoe UI Bold (a Windows font readers elsewhere
// lack) and its page numbers at the head from 11, exports the book as a zine folder: the
// page names a face of Segoe UI for bold, its file is beside the page, Georgia (every reader
// has it) is not carried, and the first page number reads 11. Expected: every step ok and
// "ALL OK". Leaves the zine in $env:TEMP\c1-zine-fonts.
//
// usage: node tools/record/drive.mjs tools/record/checks/zine-fonts.mjs --port 9237

export default {
  name: "check-zine-fonts",
  title: "Zine fonts",
  async run(d) {
    await d.waitFor("nav.tabs button", "Photos", { timeout: 900000 });
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok: !!ok });
      console.log(JSON.stringify({ step, ok: !!ok, got }));
    };
    const inv = (cmd, args) => d.invoke(cmd, args);
    const poll = async (fn, timeout = 6000) => {
      const until = Date.now() + timeout;
      let v;
      for (;;) {
        v = await fn();
        if (v || Date.now() > until) return v;
        await d.sleep(60);
      }
    };
    const when = (expr, timeout) => poll(() => d.evaluate(expr), timeout);
    const ROOM = ["side-off", "project-pool-off", "project-strip-off"];
    const keptRoom = await d.evaluate(`JSON.stringify(${JSON.stringify(ROOM)}.map((k) => localStorage.getItem(k)))`);
    const made = [];
    const keptProject = await d.evaluate(`localStorage.getItem("project")`);
    try {
      await d.evaluate(`${JSON.stringify(ROOM)}.forEach((k) => localStorage.setItem(k, "1")); location.reload()`);
      await d.sleep(1500);
      await d.waitFor("nav.tabs button", "Photos", { timeout: 120000 });
      await d.settle();
      const setup = await d.evaluate(`(async () => {
        const inv = window.__TAURI_INTERNALS__.invoke;
        const rows = (await inv("query", { filter: {}, options: { limit: 6 } })).rows;
        const p = await inv("project_create", { name: "Check fonts " + new Date().toISOString().slice(0, 19) });
        await inv("project_add_rows", { version: p.current, rows, to: null, scope: "this" });
        const doc = (await inv("project_doc", { version: p.current })).doc;
        const slots = doc.pool.map((e) => ({ id: crypto.randomUUID(), kind: { type: "photo", stack: [e.photo.key], chosen: e.photo.key }, note: "" }));
        await inv("project_edit", { version: p.current, label: "setup", coalesce: null, ops: [
          { op: "rename_section", id: doc.sequence.sections[0].id, title: "Harbour" },
          { op: "insert_slots", section: doc.sequence.sections[0].id, after: null, slots },
        ] });
        localStorage.setItem("project", p.id);
        return { id: p.id, slot: slots[0].id };
      })()`);
      made.push(setup.id);
      await d.click("nav.tabs button", "Photos");
      await when(`!document.querySelector(".projects")`);
      await d.click("nav.tabs button", "Projects");
      await d.waitFor(".projects .edition-tabs .add", "Book");
      await d.click(".projects .edition-tabs .add", "Book");
      await d.waitFor(".confirm", null);
      await d.key("a", { modifiers: 2 });
      await d.type("Fonts book", 10);
      await d.key("Enter");
      await d.waitFor(null, null, { fn: `document.querySelectorAll(".book .stage .spread [data-frame]").length > 0` });
      const edition = (await inv("project_editions", { id: setup.id }))[0].id;
      const lay = async () => (await inv("project_edition_layout", { edition })).book;
      let book = await lay();
      const styles = structuredClone(book.styles);
      styles.title.style = { ...styles.title.style, font: "Segoe UI", weight: 700 };
      await inv("project_edition_act", { edition, actions: [{ action: "set_text_styles", styles }, { action: "set_folios", folios: { ...book.folios, start: 11, at: "top" } }], label: "Fonts" });
      book = await lay();
      check("the titles are set in Segoe UI Bold", book.looks.title.font === "Segoe UI" && book.looks.title.weight === 700, book.looks.title);
      const fs = await import("node:fs");
      const path = await import("node:path");
      const out = path.join(process.env.TEMP, "c1-zine-fonts");
      fs.rmSync(out, { recursive: true, force: true });
      const preset = { format: "zine", form: "folder", layout: "spreads", paper: "a4", clear_edge: true, bleed: false, folios: true };
      const sharing = { title: "", description: "", author: "", rights: "", address: "", picture: null };
      const done = await inv("project_edition_export_zine", { edition, preset, finals: null, sharing, path: out });
      check("the zine is written", !!done?.path, done);
      const html = fs.readFileSync(path.join(out, "index.html"), "utf8");
      const face = /@font-face \{ font-family: "Segoe UI"; src: url\("(fonts\/[^"]+)"\); font-weight: ([0-9 ]+);/.exec(html);
      check("the page names a face of Segoe UI", !!face, html.match(/@font-face[^\n]*/g));
      const [lo, hi] = face ? face[2].split(" ").map(Number).concat(face[2].split(" ").map(Number)).slice(0, 2) : [0, 0];
      check("one that covers bold", lo <= 700 && 700 <= (hi || lo), face?.[2]);
      check("its file is beside the page", !!face && fs.existsSync(path.join(out, face[1])) && fs.statSync(path.join(out, face[1])).size > 10000, face?.[1]);
      check("Georgia, which every reader has, is not carried", !/font-family: "Georgia"; src/.test(html));
      const first = /class="tx folio"[^>]*><span>(\d+)</.exec(html);
      check("the page numbers count from 11", !!first && Number(first[1]) >= 11, first?.[1]);
      check("no warning about the fonts", !(done.problems ?? []).some((p) => /font/i.test(p.what)), done.problems);
    } finally {
      for (const id of made) await d.evaluate(`window.__TAURI_INTERNALS__.invoke("project_delete", { id: ${JSON.stringify(id)} }).catch(() => {})`).catch(() => {});
      await d.evaluate(keptProject === null ? `localStorage.removeItem("project")` : `localStorage.setItem("project", ${JSON.stringify(keptProject)})`).catch(() => {});
      await d.click("nav.tabs button", "Photos").catch(() => {});
      await d.evaluate(`(() => { const kept = ${keptRoom}; ${JSON.stringify(ROOM)}.forEach((k, i) => kept[i] === null ? localStorage.removeItem(k) : localStorage.setItem(k, kept[i])); location.reload(); })()`).catch(() => {});
    }
    console.log(results.every((r) => r.ok) ? "ALL OK" : `FAILED: ${results.filter((r) => !r.ok).map((r) => r.step).join("; ")}`);
  },
};
