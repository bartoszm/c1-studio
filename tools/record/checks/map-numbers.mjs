// The map's *Numbers only* switch: no thumbnails, circles with counts at every zoom.
// Checks, on the running app, over Tokyo at zooms 3, 9 and 14:
//   1. switch off: zoomed in, photos stand as thumbnails (the check has something to turn off);
//   2. switch on: no thumbnail is left on the map, every pin is a circle with a number;
//   3. zoomed in, a circle of one photo moves when dragged;
//   4. the switch is kept: the map opened again still shows circles;
//   5. switch off again: the thumbnails are back.
// Saves a screenshot of each step into the shots dir given.
//
// usage: node tools/record/drive.mjs tools/record/checks/map-numbers.mjs [shots dir] --port 9237
import { openMap } from "./map-common.mjs";

const out = process.argv.slice(2).find((a, i, all) => i > 0 && !a.startsWith("--") && all[i - 1] !== "--port");
const TOKYO = [139.7, 35.67];

/** The pins on the map: how many, how many are circles, the thumbnails left, their labels. */
const pins = (d) =>
  d.evaluate(`(() => {
    const all = [...document.querySelectorAll(".canvas .pin")];
    return {
      pins: all.length,
      discs: all.filter((p) => p.classList.contains("disc")).length,
      imgs: document.querySelectorAll(".canvas .pin img, .canvas .route-head img").length,
      unnumbered: all.filter((p) => p.classList.contains("disc") && !/\\d/.test(p.textContent)).length,
      on: document.querySelector(".map .numbers-toggle")?.getAttribute("aria-pressed"),
    };
  })()`);

/** The circles of one photo, where they are on screen. */
const singles = (d) =>
  d.evaluate(`[...document.querySelectorAll(".canvas .pin.disc")].filter((p) => p.textContent === "1" && !p.classList.contains("approx")).map((p) => {
    const r = p.getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  })`);

const results = [];
const check = (name, ok, detail) => {
  results.push({ name, ok });
  console.log(`${ok ? "PASS" : "FAIL"} ${name}: ${JSON.stringify(detail)}`);
};

async function toggle(d) {
  await d.press(".map .numbers-toggle");
  await d.sleep(1500);
}

export default {
  name: "check-map-numbers",
  title: "Map: numbers only",
  async run(d) {
    const shot = async (name) => out && d.shot(`${out}/${name}.png`);
    await d.reset();
    await d.evaluate(`localStorage.removeItem("map-numbers")`);

    // 1. Off, zoomed in: thumbnails.
    await openMap(d, { center: TOKYO, zoom: 14 });
    // The app just started may still be reading its catalog: until the pins are in.
    await d.waitFor(".canvas .pin", null, { timeout: 60000 });
    await d.sleep(1000);
    const off = await pins(d);
    await shot("1-off-z14");
    check("off, zoom 14: photos stand as thumbnails", off.on === "false" && off.imgs > 0, off);

    // 2. On: circles only, at every zoom.
    await toggle(d);
    for (const zoom of [14, 9, 3]) {
      if (zoom !== 14) await openMap(d, { center: TOKYO, zoom });
      const p = await pins(d);
      await shot(`2-on-z${zoom}`);
      check(`on, zoom ${zoom}: only numbered circles`, p.on === "true" && p.pins > 0 && p.discs === p.pins && p.imgs === 0 && p.unnumbered === 0, p);
    }

    // 3. A circle of one photo moves when dragged.
    await openMap(d, { center: TOKYO, zoom: 14 });
    const before = await singles(d);
    const box = await d.evaluate(`(() => { const r = document.querySelector(".map .canvas").getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);
    // One with room to move 70 px right, away from what covers the map's edges.
    const from = before.find((s) => s.x > box.x + 60 && s.x < box.x + box.w - 260 && s.y > box.y + 140 && s.y < box.y + box.h - 140);
    if (from) {
      const to = { x: from.x + 70, y: from.y + 40 };
      await d.drag(from.x, from.y, to.x, to.y);
      await d.sleep(2500);
      const after = await singles(d);
      const near = (list, p) => list.some((s) => Math.hypot(s.x - p.x, s.y - p.y) < 4);
      await shot("3-dragged");
      check("on: a circle of one photo moves when dragged", near(after, to), { from, to, there: near(after, to), stillAtStart: near(after, from) });
      await d.key("z", { modifiers: 2 });
      await d.sleep(2500);
      check("undo puts it back", near(await singles(d), from), { from });
    } else console.log(`SKIP drag: no circle of one photo with room to move (${before.length} in view)`);

    // 4. Kept: the map opened again.
    await openMap(d, { center: TOKYO, zoom: 14 });
    const kept = await pins(d);
    check("the switch is kept when the map opens again", kept.on === "true" && kept.imgs === 0 && kept.discs === kept.pins, kept);

    // 5. Off again.
    await toggle(d);
    const back = await pins(d);
    await shot("5-off-again");
    check("off again: the thumbnails are back", back.on === "false" && back.imgs === off.imgs, back);

    await d.reset();
    const failed = results.filter((r) => !r.ok).length;
    console.log(`${results.length - failed}/${results.length} passed`);
  },
};
