// Best of: the photos stay in view whatever a model said. An answer is put in the group
// shown off the wire (the app's `cull_group` answer gets a verdict, as Ask AI gives one):
// a reason with the rest of the answer's JSON in it, as 0.12.0 showed (issue: the photos
// pushed off the right edge), then plain words too long for one line. No model is asked
// and nothing is written. Then the comparison on its own, four photos in a narrow window.
// Also run by cull.mjs.
// Needs a library whose photos are measured (the Analysis tab) with at least two series.
// Expected: every step ok, and "ALL OK" at the end.
//
// usage: node tools/record/drive.mjs tools/record/checks/cull-layout.mjs --port 9245

/** The reason as the screenshot of the issue shows it: the other frames' in the first one's. */
const LEAKED =
  'Arms outstretched mid-dance, face sharp, full figures, clean scene."},{"frame":1,"reason":"Both faces visible, smiling, hands joined; static, less energy."},' +
  Array.from({ length: 14 }, (_, i) => `{"frame":${i + 2},"reason":"Dynamic spin, faces turned toward each other; heavier blur, frame ${i + 2}."}`).join(",");
const WORDY = "The second frame has the better expression but a hand cuts the face; ".repeat(12);

const FRAMES = `[...document.querySelectorAll(".cull .strip .frame")].length`;
const BAR = `document.querySelector(".cull .where strong")?.innerText ?? null`;

/** Where things are, for the steps to judge: the panes, the photos in them, the bars. */
const MEASURE = `(() => {
  const w = innerWidth, h = innerHeight;
  const box = (e) => { const r = e.getBoundingClientRect(); return { left: Math.round(r.left), right: Math.round(r.right), top: Math.round(r.top), bottom: Math.round(r.bottom), width: Math.round(r.width) }; };
  const cull = document.querySelector(".cull");
  // The photo as drawn (object-fit: contain): its middle is the pane's middle.
  const panes = [...document.querySelectorAll(".cull .frame[data-pane]")].map(box);
  const scrolled = [document.scrollingElement, ...document.querySelectorAll(".cull, .cull *")]
    .filter((e) => e && (e.scrollLeft > 0 && !e.classList?.contains("strip")))
    .map((e) => (e.className || e.tagName) + ":" + e.scrollLeft);
  return {
    w, h,
    cull: cull && { scrollWidth: cull.scrollWidth, clientWidth: cull.clientWidth },
    bar: box(document.querySelector(".cull > .bar")),
    compareBar: box(document.querySelector(".cull .compare > .bar")),
    strip: box(document.querySelector(".cull .strip")),
    panes,
    scrolled,
    judge: document.querySelector(".cull .judge")?.innerText ?? "",
  };
})()`;

/** Puts `said` (a reason for the best photo and a note) into every group the page reads,
 *  as a model's answer would; null takes it out. The commands' answers come back through
 *  `fetch` (Tauri's IPC protocol, whose `invoke` cannot be replaced): that is wrapped. */
const answer = (said) => `(() => {
  window.__cullSaid = ${JSON.stringify(said)};
  if (!window.__cullFetch) {
    const plain = (window.__cullFetch = window.fetch);
    window.fetch = async (input, init) => {
      const response = await plain(input, init);
      const said = window.__cullSaid;
      const url = String(input?.url ?? input);
      if (!said || !/\\/(cull_group|ask_group)(\\?|$)/.test(url) || !(response.headers.get("content-type") ?? "").includes("json")) return response;
      const r = await response.clone().json();
      if (r?.photos?.length > 1) {
        r.verdict = { provider: "claude", model: "claude-opus-5-5", sent: r.photos.length, note: said.note };
        const best = r.photos.find((p) => p.row === r.order[0]);
        if (best) best.reasons = [said.reason, ...best.reasons];
      }
      return new Response(JSON.stringify(r), { status: response.status, headers: response.headers });
    };
  }
  return window.fetch !== window.__cullFetch;
})()`;

/** The layout steps, on the Best of screen open on a series of two photos or more. */
export async function layoutSteps(d, check) {
  const until = async (js, ms = 20000) => {
    for (let t = 0; t < ms; t += 250) {
      if (await d.evaluate(js)) return true;
      await d.sleep(250);
    }
    return false;
  };
  /** Reads the group shown again, through the page's own command: away to the next and back. */
  const again = async () => {
    const was = await d.evaluate(BAR);
    await d.key("ArrowDown");
    await until(`${BAR} !== ${JSON.stringify(was)}`);
    await d.key("ArrowUp");
    await until(`${BAR} === ${JSON.stringify(was)}`);
    await until(`${FRAMES} > 0 && !!document.querySelector(".cull .judge")`);
    await d.sleep(800);
  };
  const inView = (m) => {
    const wide = (b) => b && b.left >= -1 && b.right <= m.w + 1;
    const bad = [];
    if (m.cull && m.cull.scrollWidth > m.cull.clientWidth + 1) bad.push(`the screen is ${m.cull.scrollWidth} px wide in ${m.cull.clientWidth}`);
    for (const [name, b] of Object.entries({ bar: m.bar, compareBar: m.compareBar, strip: m.strip })) if (!wide(b)) bad.push(`${name} ${JSON.stringify(b)}`);
    m.panes.forEach((p, i) => {
      if (!wide(p)) bad.push(`pane ${i} ${JSON.stringify(p)}`);
      if (p.width < 100) bad.push(`pane ${i} is ${p.width} px wide`);
    });
    if (m.scrolled.length) bad.push(`scrolled: ${m.scrolled.join(", ")}`);
    return bad;
  };

  check("the page's commands can be answered for", await d.evaluate(answer(null)), null);
  const plain = await d.evaluate(MEASURE);
  check("before any answer, the photos are in view", inView(plain).length === 0 && plain.panes.length > 0, inView(plain));

  await d.evaluate(answer({ reason: LEAKED, note: "" }));
  await again();
  let m = await d.evaluate(MEASURE);
  check("an answer with JSON in a reason: the photos stay in view", inView(m).length === 0, { bad: inView(m), panes: m.panes });
  check("…and no JSON is shown", !/[{}]|"frame"|"reason"/.test(m.judge) && m.judge.includes("clean scene."), m.judge);

  await d.evaluate(answer({ reason: WORDY, note: WORDY }));
  await again();
  m = await d.evaluate(MEASURE);
  check("a reason and a note too long for a line: the photos stay in view", inView(m).length === 0, { bad: inView(m), panes: m.panes });
  check("…and the line is cut short, the rest in its title", m.judge.length < 500 && m.judge.endsWith("…"), m.judge.length);
  const JUDGE = `(() => { const j = document.querySelector(".cull .judge"); return { open: j.classList.contains("open"), expanded: j.getAttribute("aria-expanded"), height: Math.round(j.getBoundingClientRect().height), live: document.querySelector('.cull [aria-live="polite"]')?.textContent === j.textContent }; })()`;
  const line = await d.evaluate(JUDGE);
  await d.key("i");
  await d.sleep(500);
  const whole = await d.evaluate(JUDGE);
  m = await d.evaluate(MEASURE);
  check("i shows the whole line, the photos still in view", whole.open && whole.expanded === "true" && whole.height > line.height && whole.live && inView(m).length === 0, { line, whole, bad: inView(m) });
  await d.key("i");
  await d.sleep(500);
  const collapsed = await d.evaluate(JUDGE);
  check("…and i again one line", !collapsed.open && collapsed.height === line.height, collapsed);

  // The window made narrower and wider again while the answer is shown.
  await d.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 700, deviceScaleFactor: 1, mobile: false });
  await d.sleep(600);
  m = await d.evaluate(MEASURE);
  check("in a narrow window too", inView(m).length === 0, { bad: inView(m), w: m.w });
  await d.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await d.sleep(600);
  m = await d.evaluate(MEASURE);
  check("…and wide again", inView(m).length === 0, { bad: inView(m), w: m.w });

  await d.evaluate(answer(null));
  await again();
}

/** The comparison on its own (four photos picked, `c`) in a narrow window: its panes in
 *  view, its captions within them. Run from the grid, with nothing open over it. */
export async function compareSteps(d, check) {
  const cells = await d.evaluate(`[...document.querySelectorAll(".cell")].slice(0, 4).map((e) => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })`);
  if (cells.length < 4) return check("four photos to compare", false, cells.length);
  await d.clickAt(...cells[0]);
  for (const cell of cells.slice(1)) await d.clickAt(...cell, { modifiers: 2 });
  await d.sleep(300);
  await d.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 700, deviceScaleFactor: 1, mobile: false });
  await d.key("c");
  const PANES = `document.querySelectorAll(".compare:not(.embedded) .frame[data-pane]").length`;
  for (let t = 0; t < 40 && (await d.evaluate(PANES)) < 4; t++) await d.sleep(250);
  await d.sleep(800);
  const m = await d.evaluate(`(() => {
    const box = (e) => { const r = e.getBoundingClientRect(); return { left: Math.round(r.left), right: Math.round(r.right), width: Math.round(r.width) }; };
    const c = document.querySelector(".compare:not(.embedded)");
    return {
      w: innerWidth,
      compare: c && { scrollWidth: c.scrollWidth, clientWidth: c.clientWidth },
      panes: [...document.querySelectorAll(".compare:not(.embedded) .frame[data-pane]")].map(box),
      captions: [...document.querySelectorAll(".compare:not(.embedded) .caption")].map(box),
    };
  })()`);
  const bad = [];
  if (!m.compare || m.compare.scrollWidth > m.compare.clientWidth + 1) bad.push(`the comparison is ${m.compare?.scrollWidth} px wide in ${m.compare?.clientWidth}`);
  for (const [i, b] of [...m.panes, ...m.captions].entries()) if (b.left < -1 || b.right > m.w + 1 || b.width < 100) bad.push(`${i}: ${JSON.stringify(b)}`);
  check("the comparison of four in a narrow window: panes and captions in view", m.panes.length === 4 && bad.length === 0, { bad, panes: m.panes });
  await d.key("Escape");
  await d.sleep(400);
  await d.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await d.key("Escape");
  await d.sleep(300);
}

export default {
  name: "check-cull-layout",
  title: "Best of: the photos stay in view whatever a model said",
  async run(d) {
    await d.waitFor(".cell img", null, { timeout: 900000 });
    await d.reset();
    const results = [];
    const check = (step, ok, got) => {
      results.push({ step, ok });
      console.log(JSON.stringify({ step, ok, got }));
    };
    try { await d.evaluate(`localStorage.setItem("cullKind", "series")`); } catch { /* the default */ }
    await d.key("b");
    for (let t = 0; t < 80 && !(await d.evaluate(`${FRAMES} > 0`)); t++) await d.sleep(250);
    check("b opens the first series", (await d.evaluate(FRAMES)) > 1, await d.evaluate(BAR));
    try {
      await layoutSteps(d, check);
    } finally {
      await d.evaluate(answer(null)).catch(() => {});
      await d.key("Escape");
    }
    await d.sleep(500);
    await compareSteps(d, check);
    const failed = results.filter((r) => !r.ok);
    console.log(failed.length ? `FAILED ${failed.length} of ${results.length}` : `ALL OK (${results.length})`);
  },
};
