// The second part of the `zine` clip: the zine it wrote (<work>\zine\site), paged through
// in a browser (browser.ps1): facing pages turned with the arrow keys and a click, then the
// same zine in a phone-sized frame, a page at a time with its caption below.
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { SITE } from "./zine.mjs";

const PHONE = { w: 390, h: 780 };

export default {
  name: "zine-browser",
  title: "The online zine in a browser",
  async run(d) {
    const index = path.join(SITE, "index.html");
    if (!fs.existsSync(index)) throw new Error(`no zine at ${index}: record the zine part first`);
    // The phone: the zine in a frame of a phone's size, which pages it as a phone does.
    const phone = path.join(path.dirname(SITE), "phone.html");
    fs.writeFileSync(
      phone,
      `<!doctype html><meta charset="utf-8"><title>On a phone</title>
<style>html,body{margin:0;height:100%;background:#1b1b1d;display:grid;place-items:center;font:14px system-ui;color:#999}
.phone{width:${PHONE.w}px;height:${PHONE.h}px;border:12px solid #050505;border-radius:44px;overflow:hidden;box-shadow:0 20px 60px #000a;background:#000}
iframe{width:100%;height:100%;border:0;display:block}</style>
<div class="phone"><iframe src="${pathToFileURL(index).href}#p=2"></iframe></div>`,
    );
    // Every picture loaded first, so no page turns to an empty frame.
    // (decode() of a picture on a hidden page may never settle: a few seconds at most.)
    const loaded = (doc) => `(async () => { const root = ${doc}; if (!root) return; const imgs = [...root.querySelectorAll("img")]; imgs.forEach((i) => { i.loading = "eager"; i.decoding = "sync"; }); await Promise.race([Promise.all(imgs.map((i) => (i.complete ? null : new Promise((r) => { i.onload = i.onerror = r; })))), new Promise((r) => setTimeout(r, 6000))]); })()`;
    await d.goto(pathToFileURL(index).href);
    await d.evaluate(loaded("document"));
    await d.sleep(800);
    await d.record(async () => {
      await d.caption("In a browser: facing pages, turned with the arrow keys, a click or a swipe");
      await d.sleep(2200);
      for (let i = 0; i < 3; i++) {
        await d.key("ArrowRight");
        await d.sleep(1700);
      }
      await d.clickAt(d.WIDTH * 0.78, d.HEIGHT * 0.5);
      await d.sleep(1700);
      await d.clickAt(d.WIDTH * 0.8, d.HEIGHT * 0.52);
      await d.sleep(1800);

      await d.cut(async () => {
        await d.goto(pathToFileURL(phone).href);
        await d.evaluate(`(async () => { const f = document.querySelector("iframe"); if (f.contentDocument?.readyState !== "complete") await new Promise((r) => { f.addEventListener("load", r); setTimeout(r, 6000); }); })()`);
        await d.evaluate(loaded(`document.querySelector("iframe")?.contentDocument`));
        await d.sleep(800);
      }, 0.3);
      await d.caption("On a phone, a page at a time, with its caption below in a size to read");
      await d.sleep(2200);
      // Clicks on the right half of the phone's page turn it on.
      const at = { x: d.WIDTH / 2 + PHONE.w * 0.3, y: d.HEIGHT / 2 };
      for (let i = 0; i < 5; i++) {
        await d.clickAt(at.x, at.y);
        await d.sleep(1600);
      }
      await d.sleep(600);
    });
  },
};
