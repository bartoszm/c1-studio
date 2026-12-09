// A project's version exported as a Capture One album, in its order: the plan, then the
// edits queued and shown in the Write window. Nothing is written, not even to the
// recording copy: at the end the Write window's *Undo all* takes the queue back (so start
// with nothing queued), and the project is deleted (see ../project.mjs).
import { tokyo, untokyo, room, unroom } from "../project.mjs";

export default {
  name: "export-album",
  title: "Projects: a version as a Capture One album",
  async run(d) {
    await d.reset();
    await tokyo(d, { tiles: 96 });
    await room(d, { strip: false });
    const pending = () => d.invoke("pending").then((l) => l.map((p) => p.key));
    const before = new Set(await pending());
    try {
      await d.record(async () => {
        await d.caption("Export to Capture One album… puts a version's photos into an album, in the version's order");
        await d.click(".projects .bar .pick.version");
        await d.waitFor(".pop button", "Export to Capture One album");
        await d.sleep(1200);
        await d.click(".pop button", "Export to Capture One album");
        await d.waitFor("#export-album-title", null);
        await d.sleep(1200);

        await d.caption("A new album, another one, or the one it went to last; the plan says what goes in, and what is left out and why");
        // Clicked where they are, not scrolled into view: the dialog can be wider inside
        // than it is when an album's group has a long name.
        const at = (selector, text) =>
          d.evaluate(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(selector)})].find((x) => x.innerText.includes(${JSON.stringify(text)})); const r = e.getBoundingClientRect(); return { x: r.x + 40, y: r.y + r.height / 2 }; })()`);
        let p = await at(".dialog label", "a new album");
        await d.clickAt(p.x, p.y);
        await d.sleep(500);
        p = await d.evaluate(`(() => { const r = document.querySelector(".dialog .new input").getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
        await d.clickAt(p.x, p.y);
        await d.key("a", { modifiers: 2 });
        await d.type("Tokyo after dark", 60);
        await d.sleep(2800);

        await d.caption("It is queued like any edit: Write to Capture One writes the album, sorted by hand in that order");
        await d.click(".dialog button.primary", /^Export$/);
        await d.waitFor(".dialog button.primary", /^Write to/);
        await d.sleep(1600);
        await d.click(".dialog button.primary", /^Write to/);
        await d.waitFor(".dialog button.primary", /^Write \d+ edits?$/);
        await d.sleep(3200);
      });
    } finally {
      // Off camera, the Write window's Undo all takes the queued album and its order back.
      if (await d.evaluate(`!![...document.querySelectorAll(".dialog button")].find((b) => /^Undo all/.test(b.innerText.trim()))`)) {
        await d.press(".dialog button", /^Undo all/);
        await d.press(".dialog button", /^Yes, undo it$/);
        await d.sleep(1000);
      }
      await d.key("Escape");
      const mine = (await pending()).filter((k) => !before.has(k));
      if (mine.length) await d.invoke("discard", { keys: mine });
      await untokyo(d);
      await unroom(d);
    }
  },
};
