// Start a disposable app with fresh C1_DATA_DIR, APPDATA and WEBVIEW2_USER_DATA_FOLDER,
// WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9239 and no C1_CATALOG.
// node tools/record/drive.mjs tools/record/checks/project-workspace.mjs --port 9239
// Use a new profile for every run. Only the test instance's temporary data is retained.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const sizes = [
  // viewport, minimum spread and minimum wall in CSS pixels
  [1280, 720, [300, 185], [400, 240]],
  [1920, 1080, [375, 230], [525, 315]],
  [1440, 900, [375, 230], [525, 315]],
];
const strip = ".story-strip [data-slot]";
const slots = '[...document.querySelectorAll(".story-strip [data-slot]")].map(e => e.dataset.slot)';
const focus = '.projects .hints .room button';
const spread = ".book .stage .spread";
const frame = spread + " .frame.photo";
const wall = ".walls-ed .stage .wall";

export default {
  name: "check-project-workspace",
  title: "Projects, Book and Walls",
  async run(d) {
    const when = (fn) => d.waitFor(null, null, { fn });
    const app = await d.invoke("app_version");
    console.log("Testing", app);
    assert.ok(app.commit, "Run a build with Git metadata");
    const sources = await d.invoke("sources");
    assert.ok(!sources.current && !sources.recent.length, "Use a fresh disposable profile with no open or recent sources");

    const root = fs.mkdtempSync(path.join(os.tmpdir(), "c1-workspace-"));
    console.log("Captures", root);
    const photos = path.join(root, "photos");
    fs.mkdirSync(photos);
    const media = fileURLToPath(new URL("../../../docs/media/", import.meta.url));
    for (const file of ["analysis", "details", "folders", "history", "library", "search", "viewer"]) {
      fs.copyFileSync(path.join(media, file + ".jpg"), path.join(photos, file + ".jpg"));
    }
    const name = path.basename(root);
    const { definition } = await d.invoke("folders_new", { name, roots: [photos] });
    const location = await d.invoke("folders_save", { def: definition, location: null, migrate: null });
    await d.open({ provider: "folders", location });
    const { current } = await d.invoke("sources");
    assert.equal(current.provider, "folders");
    assert.equal(path.normalize(current.location), path.normalize(location));
    assert.equal(current.name, name);
    assert.deepEqual(await d.invoke("project_list"), []);

    const capture = async (label) => {
      await d.settle();
      const state = await d.evaluate(`(() => {
        const box = s => {
          const r = document.querySelector(s)?.getBoundingClientRect();
          return r && [r.width, r.height];
        };
        return {
          width: innerWidth, height: innerHeight, scale: devicePixelRatio,
          spread: box(".book .stage .spread"), wall: box(".walls-ed .stage .wall"),
          focus: document.activeElement?.className,
          selected: [...document.querySelectorAll("[data-slot][aria-selected=true]")].map(e => e.dataset.slot),
          overflow: [...document.querySelectorAll(".pool,.walls-ed .pbar")]
            .filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.className),
        };
      })()`);
      const base = path.join(root, label + "-" + state.width);
      await d.shot(base + ".png");
      fs.writeFileSync(base + ".json", JSON.stringify({ app, ...state }, null, 2));
      return state;
    };
    const measure = async (kind) => {
      for (const [width, height, bookMin, wallMin] of sizes) {
        await d.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
        await when("innerWidth === " + width + " && innerHeight === " + height);
        const state = await capture(kind);
        const [w, h] = state[kind];
        const [mw, mh] = kind === "spread" ? bookMin : wallMin;
        assert.ok(w >= mw && h >= mh, kind + " at " + width + " measured " + w + " × " + h + ", expected at least " + mw + " × " + mh);
        assert.deepEqual(state.overflow, [], "Overflow in " + kind + " at " + width);
        assert.equal(await d.locate("main .cell"), null, "Library grid remains hidden");
        assert.equal(await d.locate(".projects .pool"), null, "Pool starts collapsed");
      }
    };
    const create = async (selector, label, title) => {
      await d.waitFor(selector, label);
      await d.click(selector, label);
      await d.waitFor(".confirm input");
      await d.key("a", { modifiers: 2 });
      await d.type(title, 10);
      await d.key("Enter");
      await when("!document.querySelector('.confirm')");
    };

    await d.click("nav.tabs button", "Projects");
    await create(".projects button", /New project/, name);
    await d.waitFor(".start-story");
    await capture("empty");
    const projects = await d.invoke("project_list");
    assert.equal(projects.length, 1);
    const [project] = projects;
    assert.equal(project.meta.name, name);
    await d.click("main .cell");
    await d.key("a", { modifiers: 2 });
    await d.waitFor(".start-story .primary", /Add 7/);
    await d.click(".start-story .primary");
    await when("document.querySelectorAll('.board [data-slot]').length === 7");
    await capture("story");
    await d.key("j", { modifiers: 2 });
    await d.sleep(250);
    const storyRoom = await d.evaluate(`(() => ({ canvas: document.querySelector('.app > header')?.classList.contains('canvas'), sidebar: !!document.querySelector('.app > aside')?.getClientRects().length, strip: document.querySelector('.pane > main')?.getBoundingClientRect().height ?? -1 }))()`);
    assert.equal(storyRoom.canvas, false, "Hiding Story's photo strip does not switch the whole app to canvas mode");
    assert.equal(storyRoom.sidebar, true, "The sidebar stays available when Story's photo strip is hidden");
    assert.equal(storyRoom.strip, 0, "Ctrl+J hides only Story's photo strip");
    await d.key("j", { modifiers: 2 });
    await d.sleep(250);
    assert.equal(await d.locate(".app.with-info"), null, "Library metadata is closed while arranging photos");
    const story = async () => (await d.invoke("project_doc", { version: project.current })).doc.sequence.sections.flatMap(s => s.slots.map(t => t.id));
    const original = await story();
    assert.equal(original.length, 7);

    await create(".edition-tabs .add", "+ Book", "Winter Light");
    await d.waitFor(frame);
    await capture("book");
    await d.click(frame);
    await measure("spread");
    await d.click(".book .top button", /^Preview$/);
    await when("document.querySelector('.book.previewing .stage')?.inert");
    await d.key("Escape");
    await when("!document.querySelector('.book.previewing')");
    await d.click(focus, /Project photos/);
    await d.waitFor(".pool [data-key]");
    assert.deepEqual((await capture("candidates")).overflow, []);
    await d.click(focus, /Project photos/);
    await when("!document.querySelector('.projects .pool')");
    await create(".edition-tabs .add", "+ Walls", "Gallery");
    await d.waitFor(wall + " [data-slot]");
    await measure("wall");
    const wallNames = '[...document.querySelectorAll(".walls-ed .room .rwall")].map(w => w.innerText.trim()).join("|")';
    await when(wallNames + ' === "Wall 1|Wall 2"');
    for (const [button, names] of [[".insert-wall", "Wall 1|Wall 3|Wall 2"], [".radd", "Wall 1|Wall 2|Wall 3"]]) {
      await d.click(".walls-ed " + button);
      await when(wallNames + " === " + JSON.stringify(names));
      await d.click(".projects .undo button[aria-label=Undo]");
      await when(wallNames + ' === "Wall 1|Wall 2"');
    }
    await d.click(wall + " [data-slot]");
    await capture("print");
    await d.click(focus, /^Focus$/);
    await d.click(".walls-ed .top button", "Print list");
    await d.waitFor(".panel.list");
    await capture("print-list");
    await d.key("Escape");
    await when("!document.querySelector('.panel.list')");
    assert.ok(await d.locate(focus + '[aria-pressed=true]', /^Focus$/), "Escape closed Print list but kept Focus");
    await d.click(focus, /^Focus$/);
    await d.click(".edition-tabs .tab", /Winter Light/);
    await d.waitFor(".story-strip select");
    const editions = await d.invoke("project_editions", { id: project.id });
    const order = async (kind) => {
      const edition = editions.find(e => e.kind === kind).id;
      return (await d.invoke("project_edition_layout", { edition })).order.map(([id]) => id);
    };
    const swapped = [original[1], original[0], ...original.slice(2)];
    const check = async (bookOrder, sharedOrder) => {
      await when(`(${slots}).join() === ${JSON.stringify(bookOrder.join())}`);
      assert.deepEqual(await story(), sharedOrder, "Stored Story order");
      assert.deepEqual(await order("book"), bookOrder, "Book order");
      assert.deepEqual(await order("walls"), sharedOrder, "Exhibition follows shared order");
    };
    await check(original, original);
    for (const local of [false, true]) {
      await d.click(strip);
      await d.key("ArrowRight", { modifiers: local ? 10 : 2 });
      await check(swapped, local ? original : swapped);
      await d.key("z", { modifiers: 2 });
      await check(original, original);
    }
    await d.evaluate(`(() => {
      const target = document.querySelector(".story-strip select");
      target.selectedIndex = 1;
      target.dispatchEvent(new Event("change", { bubbles: true }));
    })()`);
    const first = await d.locate(strip);
    const second = await d.locate(strip + '[data-slot="' + original[1] + '"]');
    await d.dragDrop(first.x, first.y, second.x + second.w / 2 - 3, second.y);
    await check(swapped, original);
    await d.key("z", { modifiers: 2 });
    await check(original, original);
    // Pin a page with text, then fork the Story and make a change in the copy only.
    await d.waitFor(".book .texttool");
    await d.click(".book .texttool");
      await d.waitFor(".book .stage .tool", null);
      await d.clickAt(...(await d.evaluate(`(() => { const r = document.querySelector(".book .stage .spread").getBoundingClientRect(); return [r.left + r.width * 0.6, r.top + r.height * 0.5]; })()`)));
    await when("document.activeElement?.matches('.book .stage [contenteditable]:focus')");
    await d.type("Winter light", 10);
    await capture("text");
    await d.key("Enter");
    await when("!document.querySelector('.book .stage [contenteditable]:focus')");
    await d.click(".edition-tabs .tab", /^Story$/);
    await d.waitFor(".board .chapter");
    await d.click(".projects .pick.version");
    await create(".pop .foot button", "+ New version", "Alternative");
    await d.waitFor(".projects .pick.version", "Alternative");
    await d.click(".board .add-chapter");
    await when("document.querySelectorAll('.board .chapter').length === 2");
    const firstDoc = await d.invoke("project_doc", { version: project.current });
    assert.equal(firstDoc.doc.sequence.sections.length, 1, "The original version retained its chapter");
    await capture("alternative");
    await d.click("nav.tabs button", "Photos");
    await when("document.querySelectorAll('main .cell.picked').length === 7");
    console.log("ALL OK", root);
  },
};
