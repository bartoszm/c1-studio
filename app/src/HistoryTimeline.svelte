<script lang="ts">
  // A document's History, docked at the left: its sessions of work as a timeline, newest
  // first under day headings (lib/timeline.ts). A session row says when, how many edits and
  // what changed in the end, with the first photos as it left them; one that ends on a
  // named state is a checkpoint (a bookmark and a bigger cover); undone edits wait in a row
  // of their own beside the session they were made in. Any row but an undone one is looked
  // at (the board shows that state, read-only, marked against now: ProjectsPane); a session
  // opens to its edits (▸, →), or every one does (Show every change). Each edit has one ⋯
  // menu. A tree for the keyboard: ↑ ↓ move and look after a moment, → ← open and close,
  // Space looks now, Esc goes back to now, Shift+F10 the menu.
  //
  // A session's edits are read when it opens, a page at a time. After an edit, the newest
  // sessions are read again (a moment after the last of a burst) over those held.
  //
  // What it reads comes through a `TimelineSource`, so another document (a book) can have
  // the same panel.
  import { untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import Menu from "./Menu.svelte";
  import * as api from "./lib/api";
  import type { Glanced, TimelinePage, TimelineSession } from "./lib/api";
  import { keepFlag, readFlag } from "./lib/stored";
  import { latestOnly } from "./lib/versions";
  import {
    MADE_KEY, agoText, dayGroups, editsOf, editsText, joinPages, madeText, rangeOf, rangeText, refreshPages, sessionKey, sessionSays,
    summaryParts, targetOf, timelineRows, undoneKey, undoneText, whenLong, withOlder, type Row, type SessionEdits, type Target,
    type TimelineSource,
  } from "./lib/timeline";

  let {
    source, title, photos, looking, readOnly, onlook, onrestore, onname, onbranch, onpick, onsave, onclose, onerror,
  }: {
    source: TimelineSource;
    /** What the history is of: the version's name. */
    title: string;
    /** How many photos the document shows now. */
    photos: number;
    /** The row looked at; none: now. */
    looking: string | null;
    /** Why the document cannot be changed here, if it cannot: Restore and Name are off. */
    readOnly: string | null;
    /** Look at the state a row stands for; null: back to now. */
    onlook: (target: Target | null) => void;
    onrestore: (target: Target) => void;
    /** Name (or rename) the revision `rev`, called `name` now. */
    onname: (rev: number, name: string | null, at: number) => void;
    /** A new version from the revision `rev`. */
    onbranch: (rev: number, at: number) => void;
    /** Compare now with the state a row stands for, to bring back some of its changes. */
    onpick: (target: Target) => void;
    /** Save the state now as a checkpoint (rename it when it has a name). */
    onsave: (name: string | null) => void;
    onclose: () => void;
    onerror: (text: string) => void;
  } = $props();

  /** The sessions a page holds; the rows' thumbnails, read so many at a time. */
  const PAGE = 30;
  const TILES = 8;
  const BATCH = 8;
  /** How long after a change the History reads again: a burst of edits reads once. */
  const SETTLE = 250;

  let page = $state.raw<TimelinePage | null>(null);
  let sessions = $state.raw<TimelineSession[]>([]);
  let loadingOlder = $state(false);
  let every = $state(readFlag("history-every"));
  const open = new SvelteSet<string>();
  const openUndone = new SvelteSet<string>();
  /** The glances read, by revision. */
  let glanced = $state.raw(new Map<number, Glanced>());
  /** The edits read of the sessions opened, by their first revision. */
  let edits = $state.raw(new Map<number, SessionEdits>());
  /** The row with the keyboard focus (the tree's one tab stop). */
  let focusKey = $state<string | null>(null);
  let menu = $state.raw<{ target: Target; x: number; y: number; from: HTMLElement | null } | null>(null);
  let tree = $state<HTMLElement>();
  let scroller = $state<HTMLElement>();

  let rows = $derived(timelineRows(sessions, page?.more ? null : (page?.made ?? null), { every, open, openUndone, edits }));
  let groups = $derived(dayGroups(rows));
  let madeAt = $derived(page?.made?.at ?? null);
  /** The head as the timeline has it: its name and when it was made. */
  let head = $derived.by(() => {
    if (!page) return null;
    const rev = page.head.rev;
    if (rev === 0 && page.made) return { rev, name: page.made.name, at: page.made.at };
    const now = page.now;
    return now?.rev === rev ? { rev, name: now.name, at: now.at } : { rev, name: null, at: null };
  });

  const fail = (e: unknown) => onerror(String(e));
  const reads = latestOnly((q: api.TimelineQuery) => source.read(q));

  /** The lowest revision the head stood at since the sessions held were asked for: nothing
   *  at or below it changed since (see `refreshPages`); `lowSince`, since the last read was
   *  asked for, which becomes `low` once that read is shown (one asked for later drops it). */
  let low = Infinity;
  let lowSince = Infinity;
  /** Reads the newest sessions again, after an edit, an undo, a restore: only a page of
   *  them, over the older ones held when nothing of those can have changed; else (or
   *  `deep`, after a name given) as many as are shown. */
  async function readAgain(deep: boolean) {
    const doc = source.doc;
    const since = Math.min(low, source.head);
    const asked = deepAsked;
    lowSince = source.head;
    try {
      const all = deep || asked !== deepShown || !page || !sessions.length;
      const next = await reads.run({ sessions: all ? Math.max(PAGE, sessions.length) : PAGE });
      if (!next || doc !== source.doc) return;
      // The newest session's end may have changed in place (an edit joined to it).
      const stale = next.sessions[0]?.end;
      if (stale != null && glanced.has(stale)) {
        const g = new Map(glanced);
        g.delete(stale);
        glanced = g;
      }
      const joined = all || !page || !next.more ? null : refreshPages(sessions, next.sessions, false, Math.min(since, page.head.rev, next.head.rev));
      if (all || !page || !next.more) {
        page = next;
        sessions = next.sessions;
      } else if (joined) {
        // The older sessions held stay, and so do where the next older page starts and the
        // version as made (its name given reads all again).
        page = { ...next, more: page.more, made: page.made };
        sessions = joined;
      } else {
        await readAgain(true);
        return;
      }
      if (all) {
        // A name may have changed anywhere: the edits read are read again.
        if (asked !== deepShown) edits = new Map();
        deepShown = asked;
      }
      low = lowSince;
    } catch (e) {
      fail(e);
    }
  }
  async function readOlder() {
    if (!page?.more || loadingOlder) return;
    loadingOlder = true;
    const doc = source.doc;
    const from = page.more;
    try {
      const older = await source.read({ before: from.before, path: from.path, sessions: PAGE });
      // Another document, or read again meanwhile from elsewhere (an edit that a page read
      // again could not join): this page does not follow what is held any more.
      if (doc !== source.doc || page?.more?.before !== from.before || page.more.path !== from.path) return;
      sessions = joinPages(sessions, older.sessions);
      page = { ...older, head: page.head, now: page.now };
    } catch (e) {
      fail(e);
    } finally {
      loadingOlder = false;
    }
  }

  // Another document: read it, closed. This one changed: read again once the changes
  // settle (a burst of edits reads once), all shown when a name may have changed.
  let readFor: string | null = null;
  let deepFor = "";
  /** Asked for reading all shown again (a name given), and the last such read shown: one
   *  dropped for a later read is still owed. */
  let deepAsked = 0;
  let deepShown = 0;
  let settle: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const stamp = source.stamp;
    const deep = source.deep;
    const head = source.head;
    const doc = source.doc;
    untrack(() => {
      void stamp;
      clearTimeout(settle);
      if (readFor !== doc) {
        readFor = doc;
        deepFor = deep;
        deepShown = deepAsked;
        low = lowSince = Infinity;
        sessions = [];
        page = null;
        glanced = new Map();
        edits = new Map();
        editsReading.clear();
        waiting = [];
        reading = new Set();
        open.clear();
        openUndone.clear();
        focusKey = null;
        void readAgain(true);
        return;
      }
      low = Math.min(low, head);
      lowSince = Math.min(lowSince, head);
      if (deep !== deepFor) {
        deepFor = deep;
        deepAsked++;
      }
      settle = setTimeout(() => void readAgain(false), SETTLE);
    });
  });
  $effect(() => () => clearTimeout(settle));

  // The edits of the sessions opened, read when they show (all at once when every change
  // is), and older ones a page at a time.
  const editsReading = new Set<string>();
  const editsKey = (s: TimelineSession) => `${source.doc}:${s.first}:${s.last}:${s.end}`;
  async function readEdits(want: TimelineSession[]) {
    const todo = want.filter((s) => !editsReading.has(editsKey(s)));
    if (!todo.length) return;
    const keys = todo.map(editsKey);
    for (const k of keys) editsReading.add(k);
    const doc = source.doc;
    try {
      const read = await source.edits(todo.map((s) => rangeOf(s)));
      if (doc !== source.doc) return;
      const m = new Map(edits);
      todo.forEach((s, i) => {
        // A session that changed meanwhile waits for its own read.
        const now = sessions.find((x) => x.first === s.first);
        if (!now || (now.last === s.last && now.end === s.end)) m.set(s.first, { last: s.last, end: s.end, revisions: read[i].revisions, more: read[i].more });
      });
      edits = m;
    } catch (e) {
      fail(e);
    } finally {
      for (const k of keys) editsReading.delete(k);
    }
  }
  $effect(() => {
    const want = new Map<number, TimelineSession>();
    for (const r of rows) if (r.kind === "loading" && r.session) want.set(r.session.first, r.session);
    if (want.size) untrack(() => void readEdits([...want.values()]));
  });
  let readingEarlier = $state<number | null>(null);
  async function readEarlier(s: TimelineSession) {
    const held = editsOf(s, edits);
    if (!held || held.more == null || readingEarlier !== null) return;
    readingEarlier = s.first;
    const doc = source.doc;
    try {
      const [older] = await source.edits([rangeOf(s, held.more)]);
      // Read again meanwhile (the session changed): what was held is not its any more.
      if (doc !== source.doc || edits.get(s.first) !== held) return;
      edits = new Map(edits).set(s.first, withOlder(held, older));
    } catch (e) {
      fail(e);
    } finally {
      readingEarlier = null;
    }
  }

  // Thumbnails: the rows that come into view, read a batch at a time; another document
  // drops what was waiting (and what comes back for the one before).
  let waiting: number[] = [];
  let reading = new Set<number>();
  let flushing = false;
  async function flush() {
    if (flushing) return;
    flushing = true;
    try {
      while (waiting.length) {
        const batch = waiting.splice(0, BATCH);
        const now = reading;
        for (const r of batch) now.add(r);
        const doc = source.doc;
        try {
          const read = await source.glances(batch, TILES);
          if (doc !== source.doc) continue;
          const g = new Map(glanced);
          for (const x of read) g.set(x.rev, x);
          glanced = g;
        } finally {
          for (const r of batch) now.delete(r);
        }
      }
    } catch (e) {
      fail(e);
    } finally {
      flushing = false;
    }
  }
  function want(rev: number) {
    if (glanced.has(rev) || reading.has(rev) || waiting.includes(rev)) return;
    waiting.push(rev);
    queueMicrotask(flush);
  }
  // A row in view of the timeline's scroller (or 200px from it) asks for the glance of the
  // state it shows: again when that changes under it (a new edit ends the newest session
  // elsewhere, or joins its end).
  const visible = new Set<Element>();
  const revOf = new Map<Element, number | null>();
  let seen: IntersectionObserver | null = null;
  $effect(() => {
    const root = scroller;
    if (!root) return;
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) {
            visible.delete(e.target);
            continue;
          }
          visible.add(e.target);
          const rev = revOf.get(e.target);
          if (rev != null) want(rev);
        }
      },
      { root, rootMargin: "200px 0px" },
    );
    for (const node of revOf.keys()) io.observe(node);
    seen = io;
    return () => {
      io.disconnect();
      seen = null;
      visible.clear();
    };
  });
  function glance(node: HTMLElement, rev: number | null) {
    revOf.set(node, rev);
    seen?.observe(node);
    return {
      update(next: number | null) {
        revOf.set(node, next);
        if (next != null && visible.has(node)) want(next);
      },
      destroy() {
        seen?.unobserve(node);
        visible.delete(node);
        revOf.delete(node);
      },
    };
  }
  // A glance dropped (the newest session's end, changed in place) is asked for again while
  // its row is in view.
  $effect(() => {
    void glanced;
    untrack(() => {
      for (const [node, rev] of revOf) if (rev != null && visible.has(node)) want(rev);
    });
  });

  // The tree's keys.
  let lookLater: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(lookLater));
  const items = () => [...(tree?.querySelectorAll<HTMLElement>("[role=treeitem]") ?? [])];
  /** The row the keys are on: the one focused, else the one looked at, else the first. */
  let stop = $derived(rows.some((r) => r.key === focusKey) ? focusKey : rows.some((r) => r.key === looking) ? looking : (rows[0]?.key ?? null));

  /** Looks at a row's state; a click on the row looked at goes back to now (`keep`, the
   *  keys: it stays). */
  function look(row: Row, keep = false) {
    clearTimeout(lookLater);
    focusKey = row.key;
    if (row.kind === "undone") {
      toggle(row);
      return;
    }
    if (row.kind === "more" && row.session) {
      void readEarlier(row.session);
      return;
    }
    const t = targetOf(row, madeAt);
    if (!t) return;
    if (looking !== row.key) onlook(t);
    else if (!keep) onlook(null);
  }
  function toggle(row: Row, to?: boolean) {
    const set = row.kind === "undone" ? openUndone : open;
    if (row.expanded === null || (to !== undefined && row.expanded === to)) return;
    if (set.has(row.key)) set.delete(row.key);
    else set.add(row.key);
  }
  function moveTo(key: string | null | undefined, later: boolean) {
    if (!key) return;
    focusKey = key;
    const el = tree?.querySelector<HTMLElement>(`[data-key="${key}"]`);
    el?.focus();
    el?.scrollIntoView({ block: "nearest" });
    clearTimeout(lookLater);
    const row = rows.find((r) => r.key === key);
    if (later && row && row.kind !== "undone") {
      lookLater = setTimeout(() => {
        const t = targetOf(row, madeAt);
        if (t && looking !== row.key) onlook(t);
      }, 300);
    }
  }
  function parentOf(row: Row): string | null {
    if (row.level !== 2 || !row.session) return null;
    return row.undone ? undoneKey(row.session) : sessionKey(row.session);
  }
  function treeKey(e: KeyboardEvent, row: Row) {
    if (e.target !== e.currentTarget) return;
    const all = rows.map((r) => r.key);
    const i = all.indexOf(row.key);
    let handled = true;
    switch (e.key) {
      case "ArrowDown":
        moveTo(all[Math.min(all.length - 1, i + 1)], true);
        break;
      case "ArrowUp":
        moveTo(all[Math.max(0, i - 1)], true);
        break;
      case "Home":
        moveTo(all[0], true);
        break;
      case "End":
        moveTo(all.at(-1), true);
        break;
      case "ArrowRight":
        if (row.expanded === false) toggle(row, true);
        else if (row.expanded === true) moveTo(all[i + 1], true);
        break;
      case "ArrowLeft":
        if (row.expanded === true) toggle(row, false);
        else moveTo(parentOf(row), true);
        break;
      case "Enter":
        if (row.expanded === false || row.kind === "undone") toggle(row);
        else look(row, true);
        break;
      case " ":
        look(row, true);
        break;
      case "Escape":
        clearTimeout(lookLater);
        if (looking) onlook(null);
        else handled = false;
        break;
      case "F10":
        if (!e.shiftKey) return;
        openMenu(row, e.currentTarget as HTMLElement);
        break;
      case "ContextMenu":
        openMenu(row, e.currentTarget as HTMLElement);
        break;
      default:
        handled = false;
    }
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }
  function openMenu(row: Row, el: HTMLElement, at?: { x: number; y: number }) {
    const t = targetOf(row, madeAt);
    if (!t) return;
    const r = el.getBoundingClientRect();
    menu = { target: t, x: at?.x ?? r.left + 40, y: at?.y ?? r.top + 22, from: el };
  }
  function closeMenu() {
    const from = menu?.from;
    menu = null;
    from?.focus();
  }
  // Runs before the menu closes, while what its items read is still there.
  const act = (run: () => unknown) => () => {
    const from = menu?.from;
    run();
    menu = null;
    if (!document.activeElement || document.activeElement === document.body) from?.focus();
  };
  function menuKey(e: KeyboardEvent) {
    if (!menu) return;
    const list = [...document.querySelectorAll<HTMLButtonElement>(".history-menu button:not(:disabled)")];
    const i = list.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape" || e.key === "Tab") closeMenu();
    else if (e.key === "ArrowDown") list[(i + 1) % list.length]?.focus();
    else if (e.key === "ArrowUp") list[(i - 1 + list.length) % list.length]?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  $effect(() => {
    if (menu) queueMicrotask(() => document.querySelector<HTMLButtonElement>(".history-menu button:not(:disabled)")?.focus());
  });

  function toggleEvery() {
    every = !every;
    keepFlag("history-every", every);
    open.clear();
  }
  /** The thumbnails of a state: its first photos, and how many more. */
  const thumbsOf = (rev: number | null) => (rev == null ? undefined : glanced.get(rev));
  /** What a session changed, for its row's label. */
  const saysOf = (s: TimelineSession, parts: { text: string }[]) => (parts.length ? parts.map((p) => p.text).join(", ") : sessionSays(s));
  const madeLabel = $derived(page?.made ? madeText(page, null) : "");
  const headLine = $derived(
    head ? `${head.name ? `checkpoint “${head.name}”` : head.at != null ? agoText(head.at) : "now"} · ${photos} photo${photos === 1 ? "" : "s"}` : "",
  );
</script>

<svelte:window onkeydown={menuKey} />

<aside class="history" aria-label="History of {title}">
  <div class="hh">
    <b>History</b><span class="muted">· {title}</span>
    <span class="sp"></span>
    <button class="x" aria-label="Close the history" title="Close the history" onclick={onclose}>×</button>
  </div>
  <div class="nowbar" class:on={!looking}>
    <button class="nowb" aria-pressed={!looking} title="The version as it is now (Esc)" onclick={() => onlook(null)}>
      <span class="ring" aria-hidden="true"></span>
      <span class="nowt"><b>Now</b><span class="muted">{headLine}</span></span>
    </button>
    <button
      class="btn sm save"
      disabled={!!readOnly || !head}
      title={readOnly ? `Read-only: ${readOnly}` : head?.name ? "Rename the checkpoint the version stands at" : "Name the state now, to find it again: it closes its session"}
      onclick={() => onsave(head?.name ?? null)}
    >{head?.name ? "Rename…" : "Save checkpoint…"}</button>
  </div>
  <label class="every"><input type="checkbox" checked={every} onchange={toggleEvery} /> Show every change</label>
  <div class="tl" bind:this={scroller}>
    {#if page && !rows.length}
      <p class="empty">No edits yet. Every change is kept here, grouped into sessions. Name a state with “Save checkpoint…” to find it again.</p>
    {/if}
    <div role="tree" aria-label="History of {title}, newest first" bind:this={tree}>
      {#each groups as g, gi (g.day + gi)}
        <div role="group" aria-label={g.day}>
          <div class="day" aria-hidden="true">{g.day}</div>
          {#each g.rows as row (row.key)}
            {@const s = row.session}
            {@const on = looking === row.key}
            {#if row.kind === "session" && s}
              {@const parts = s.summary ? summaryParts(s.summary) : []}
              {@const rs = s.restored}
              {@const gl = thumbsOf(s.end)}
              {@const isHead = s.end === page?.head.rev}
              <div
                class="ti ses"
                class:on
                role="treeitem"
                aria-level={1}
                aria-expanded={row.expanded ?? undefined}
                aria-selected={on}
                aria-label="{rangeText(s.begun, s.ended)}, {editsText(s.edits)}{rs ? `, ${rs}` : ''}: {saysOf(s, parts)}{isHead ? ', the state now' : ''}"
                tabindex={stop === row.key ? 0 : -1}
                data-key={row.key}
                onclick={() => look(row)}
                onkeydown={(e) => treeKey(e, row)}
                oncontextmenu={(e) => { e.preventDefault(); openMenu(row, e.currentTarget, { x: e.clientX, y: e.clientY }); }}
              >
                <span class="rail" aria-hidden="true"><i class="dot"></i></span>
                <div class="rb">
                  <div class="l1">
                    <b>{rangeText(s.begun, s.ended)}</b><span class="muted">{editsText(s.edits)}</span>
                    {#if isHead}<span class="nowtag">NOW</span>{/if}
                    <span class="sp"></span>
                    <button class="car" tabindex="-1" aria-hidden="true" title={row.expanded ? "Hide each change" : "Show each change"} onclick={(e) => { e.stopPropagation(); focusKey = row.key; toggle(row); }}>{row.expanded ? "▾" : "▸"}</button>
                  </div>
                  {#if rs}<span class="rsl" title={rs}>↺ {rs}</span>{/if}
                  <div class="sum">
                    {#each parts as p, k (k)}{#if k}<span class="dsep">·</span>{/if}<span class="sx {p.kind}">{p.text}</span>{:else}<span class="muted" class:unread={!!s.unreadable} title={s.unreadable ?? undefined}>{sessionSays(s)}</span>{/each}
                  </div>
                  <div class="ths" aria-hidden="true" use:glance={s.end} title={gl?.unreadable ? "Saved by a newer C1 Studio: shown as far as this one reads it" : undefined}>
                    {#if gl}
                      {#each gl.shown as ph (ph.key)}
                        {#if ph.row != null}<img src={api.thumbUrl(ph.row)} alt="" loading="lazy" decoding="async" />{:else}<i></i>{/if}
                      {/each}
                      {#if gl.photos > gl.shown.length}<span>+{gl.photos - gl.shown.length}</span>{/if}
                    {:else}
                      {#each Array(4) as _, k (k)}<i></i>{/each}
                    {/if}
                  </div>
                </div>
              </div>
            {:else if row.kind === "checkpoint" && s}
              {@const parts = s.summary ? summaryParts(s.summary) : []}
              {@const gl = thumbsOf(s.end)}
              {@const cover = gl?.shown.find((p) => p.row != null)}
              {@const isHead = s.end === page?.head.rev}
              <div
                class="ti cp"
                class:on
                role="treeitem"
                aria-level={1}
                aria-expanded={row.expanded ?? undefined}
                aria-selected={on}
                aria-label="Checkpoint “{s.name}”, {rangeText(s.begun, s.ended)}, {editsText(s.edits)}: {saysOf(s, parts)}{gl ? `, ${gl.photos} photos` : ''}{isHead ? ', the state now' : ''}"
                tabindex={stop === row.key ? 0 : -1}
                data-key={row.key}
                onclick={() => look(row)}
                onkeydown={(e) => treeKey(e, row)}
                oncontextmenu={(e) => { e.preventDefault(); openMenu(row, e.currentTarget, { x: e.clientX, y: e.clientY }); }}
              >
                <span class="rail" aria-hidden="true"><svg class="bm" viewBox="0 0 24 24" fill="currentColor"><path d="M6 3h12v18l-6-4.5L6 21z" /></svg></span>
                <div class="rb">
                  <div class="cpb">
                    <span class="cov" use:glance={s.end}>{#if cover?.row != null}<img src={api.thumbUrl(cover.row)} alt="" decoding="async" />{/if}</span>
                    <div class="cpt">
                      <span class="cpk">Checkpoint{#if isHead} <span class="nowtag">NOW</span>{/if}</span>
                      <b title={s.name ?? ""}>{s.name}</b>
                      <span class="muted">{rangeText(s.begun, s.ended)} · {editsText(s.edits)}{gl ? ` · ${gl.photos} photo${gl.photos === 1 ? "" : "s"}` : ""}</span>
                    </div>
                    <span class="sp"></span>
                    <button class="car" tabindex="-1" aria-hidden="true" title={row.expanded ? "Hide each change" : "Show each change"} onclick={(e) => { e.stopPropagation(); focusKey = row.key; toggle(row); }}>{row.expanded ? "▾" : "▸"}</button>
                  </div>
                  <div class="sum">
                    {#each parts as p, k (k)}{#if k}<span class="dsep">·</span>{/if}<span class="sx {p.kind}">{p.text}</span>{:else}<span class="muted" class:unread={!!s.unreadable} title={s.unreadable ?? undefined}>{s.unreadable ? sessionSays(s) : "no net change"}</span>{/each}
                  </div>
                  {#if gl && gl.shown.length > 1}
                    <div class="ths" aria-hidden="true">
                      {#each gl.shown.slice(1) as ph (ph.key)}
                        {#if ph.row != null}<img src={api.thumbUrl(ph.row)} alt="" loading="lazy" decoding="async" />{:else}<i></i>{/if}
                      {/each}
                      {#if gl.photos > gl.shown.length}<span>+{gl.photos - gl.shown.length}</span>{/if}
                    </div>
                  {/if}
                </div>
              </div>
            {:else if row.kind === "undone" && s}
              <div
                class="ti und"
                role="treeitem"
                aria-level={1}
                aria-expanded={row.expanded ?? undefined}
                aria-selected="false"
                aria-label="{undoneText(s.undone)}, {rangeText(s.begun, s.ended)}"
                tabindex={stop === row.key ? 0 : -1}
                data-key={row.key}
                onclick={() => look(row)}
                onkeydown={(e) => treeKey(e, row)}
              >
                <span class="rail" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="6" cy="5" r="2" /><circle cx="6" cy="19" r="2" /><circle cx="18" cy="7" r="2" /><path d="M6 7v10M18 9c0 5-7 4-11 8.5" /></svg></span>
                <div class="rb">
                  <div class="l1">
                    <span class="ul">{undoneText(s.undone)}</span>
                    {#if s.edits === 0}<span class="muted">{rangeText(s.begun, s.ended)}</span>{/if}
                    <span class="car" aria-hidden="true">{row.expanded ? "▾" : "▸"}</span>
                  </div>
                </div>
              </div>
            {:else if row.kind === "raw" && row.rev}
              {@const r = row.rev}
              {@const isHead = r.rev === page?.head.rev}
              <div
                class="ti raw"
                class:off={!r.on_path}
                class:on
                role="treeitem"
                aria-level={2}
                aria-selected={on}
                aria-label="{whenLong(r.at)} {r.label || 'Change'}{r.name ? `, checkpoint ${r.name}` : ''}{r.on_path ? '' : ', undone'}{isHead ? ', the state now' : ''}"
                tabindex={stop === row.key ? 0 : -1}
                data-key={row.key}
                onclick={() => look(row)}
                onkeydown={(e) => treeKey(e, row)}
                oncontextmenu={(e) => { e.preventDefault(); openMenu(row, e.currentTarget, { x: e.clientX, y: e.clientY }); }}
              >
                <span class="tm">{rangeText(r.at, r.at)}</span>
                <span class="lb" title={r.label}>{#if r.name}<span class="bmk" aria-hidden="true">◆</span>{r.name}: {/if}{r.label || "Change"}</span>
                {#if r.ops > 1}<span class="oc">{r.ops} ops</span>{/if}
                {#if isHead}<span class="nowtag">NOW</span>{/if}
                <button class="more" tabindex="-1" aria-label="Actions for {r.label}" aria-haspopup="menu" title="Look, restore, name, new version" onclick={(e) => { e.stopPropagation(); focusKey = row.key; openMenu(row, e.currentTarget.closest("[role=treeitem]") as HTMLElement); }}>⋯</button>
              </div>
            {:else if (row.kind === "loading" || row.kind === "more") && s}
              {@const busy = row.kind === "loading" || readingEarlier === s.first}
              <div
                class="ti sub"
                role="treeitem"
                aria-level={2}
                aria-selected="false"
                aria-busy={busy}
                aria-label={row.kind === "loading" ? "Reading the changes" : "Show earlier changes"}
                tabindex={stop === row.key ? 0 : -1}
                data-key={row.key}
                onclick={() => look(row)}
                onkeydown={(e) => treeKey(e, row)}
              >
                {row.kind === "loading" ? "Reading the changes…" : busy ? "Reading earlier changes…" : "Show earlier changes"}
              </div>
            {:else if row.kind === "made" && page?.made}
              {@const isHead = page.head.rev === 0}
              <div
                class="ti made"
                class:on
                role="treeitem"
                aria-level={1}
                aria-selected={on}
                aria-label="Made {whenLong(page.made.at)}, {madeLabel}{page.made.name ? `, checkpoint ${page.made.name}` : ''}{isHead ? ', the state now' : ''}"
                tabindex={stop === row.key ? 0 : -1}
                data-key={MADE_KEY}
                onclick={() => look(row)}
                onkeydown={(e) => treeKey(e, row)}
                oncontextmenu={(e) => { e.preventDefault(); openMenu(row, e.currentTarget, { x: e.clientX, y: e.clientY }); }}
              >
                <span class="rail end" aria-hidden="true"><i class="dot sq"></i></span>
                <div class="rb">
                  <div class="l1"><b>Made</b><span class="muted">{rangeText(page.made.at, page.made.at)}</span>{#if isHead}<span class="nowtag">NOW</span>{/if}</div>
                  {#if page.made.name}<span class="rsl named" title="A checkpoint: the version as it was made"><span class="bmk" aria-hidden="true">◆</span> {page.made.name}</span>{/if}
                  <div class="sum muted">{madeLabel}</div>
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
    {#if page?.more}
      <button class="older" disabled={loadingOlder} aria-busy={loadingOlder} onclick={readOlder}>{loadingOlder ? "Reading older sessions…" : "Show older sessions"}</button>
    {/if}
  </div>
</aside>

{#if menu}
  {@const t = menu.target}
  {@const isHead = t.rev === page?.head.rev}
  <Menu x={menu.x} y={menu.y} class="history-menu" title="{whenLong(t.at)} · {t.what}" onclose={closeMenu}>
    <button role="menuitem" onclick={act(() => onlook(t))}>Preview</button>
    <button role="menuitem" disabled={!!readOnly || isHead} title={readOnly ? `Read-only: ${readOnly}` : isHead ? "This is the state now" : "Make it the state shown, as a new step: Ctrl+Z undoes it"} onclick={act(() => onrestore(t))}>
      Restore to here{#if readOnly}<span class="key">read-only</span>{:else if isHead}<span class="key">the state now</span>{/if}
    </button>
    <button role="menuitem" disabled={!!readOnly} title={readOnly ? `Read-only: ${readOnly}` : ""} onclick={act(() => onname(t.rev, t.name, t.at))}>
      {t.name ? "Rename checkpoint…" : "Name…"}{#if readOnly}<span class="key">read-only</span>{/if}
    </button>
    <button role="menuitem" disabled={!!readOnly || isHead} title={readOnly ? `Read-only: ${readOnly}` : isHead ? "This is the state now" : "Compare now with this state, and bring back only what you tick, as a new step"} onclick={act(() => onpick(t))}>
      Pick changes from here…{#if readOnly}<span class="key">read-only</span>{:else if isHead}<span class="key">the state now</span>{/if}
    </button>
    <button role="menuitem" onclick={act(() => onbranch(t.rev, t.at))}>New version from here…</button>
  </Menu>
{/if}

<style>
  .history { width: 300px; flex: none; display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--line); background: #1e1e1e; font-size: 12px; }
  .muted { color: var(--muted); }
  .sp { flex: 1; }
  .hh { display: flex; align-items: center; gap: 6px; padding: 0 6px 0 12px; height: 32px; border-bottom: 1px solid var(--line); flex: none; white-space: nowrap; }
  .x { width: 22px; height: 22px; border-radius: 4px; color: var(--muted); font-size: 14px; }
  .x:hover { background: var(--hover); color: var(--text); }
  .nowbar { display: flex; align-items: center; gap: 6px; padding: 6px 8px 6px 6px; border-bottom: 1px solid var(--line); flex: none; }
  .nowb { flex: 1; display: flex; align-items: center; gap: 8px; text-align: left; padding: 5px 6px; border-radius: 6px; white-space: nowrap; overflow: hidden; }
  .nowb:hover { background: var(--hover); }
  .nowbar.on .nowb { background: #1d2533; box-shadow: inset 0 0 0 1px #4fa3e055; }
  .nowt { display: flex; flex-direction: column; line-height: 1.25; overflow: hidden; }
  .nowt .muted { font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; }
  .ring { width: 12px; height: 12px; border-radius: 50%; border: 2px solid var(--queued); flex: none; margin: 0 5px; }
  .nowbar.on .ring { background: var(--queued); }
  .btn { border: 1px solid var(--line); border-radius: 4px; padding: 2px 9px; white-space: nowrap; }
  .btn:hover:not(:disabled) { background: var(--hover); }
  .btn:disabled { opacity: 0.45; cursor: default; }
  .every { display: flex; align-items: center; gap: 7px; padding: 5px 12px; border-bottom: 1px solid var(--line); color: var(--muted); flex: none; cursor: pointer; }
  .tl { flex: 1; overflow: auto; padding: 0 0 14px; position: relative; }
  .day { position: sticky; top: 0; z-index: 3; background: #1e1e1e; padding: 9px 12px 4px 34px; font-size: 10.5px; font-weight: 700; color: var(--muted); text-transform: uppercase; letter-spacing: 0.07em; }
  .ti { display: flex; gap: 4px; padding: 6px 8px 7px 0; margin: 0 6px; border-radius: 6px; cursor: pointer; position: relative; outline: none; }
  .ti:hover { background: #ffffff08; }
  .ti.on { background: #22324d; box-shadow: inset 3px 0 0 var(--queued); }
  .ti:focus-visible { outline: 2px solid #cfe0ff; outline-offset: -2px; }
  .rail { width: 26px; flex: none; position: relative; display: flex; justify-content: center; align-items: flex-start; color: var(--muted); }
  .rail::before { content: ""; position: absolute; top: -7px; bottom: -8px; left: 50%; width: 2px; margin-left: -1px; background: var(--line); }
  .rail.end::before { bottom: auto; height: 14px; }
  .dot { position: relative; margin-top: 4px; width: 10px; height: 10px; border-radius: 50%; background: #6b7280; box-shadow: 0 0 0 3px #1e1e1e; }
  .ti.on .dot { background: var(--queued); }
  .dot.sq { border-radius: 2px; background: #2d3036; border: 1.5px solid var(--muted); }
  .rb { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .l1 { display: flex; align-items: baseline; gap: 7px; white-space: nowrap; }
  .l1 b { font-weight: 600; }
  .l1 .muted { font-size: 11.5px; }
  .car { width: 20px; height: 18px; border-radius: 4px; color: var(--muted); font-size: 11px; flex: none; align-self: center; }
  .car:hover { background: var(--hover); color: var(--text); }
  .nowtag { font-size: 10px; font-weight: 700; color: #0b1220; background: var(--queued); border-radius: 3px; padding: 0 4px; line-height: 14px; align-self: center; letter-spacing: 0; }
  .sum { color: #cfd4dc; line-height: 1.45; }
  .sx { white-space: nowrap; }
  .sx::before { content: ""; display: inline-block; width: 7px; height: 7px; border-radius: 50%; margin-right: 4px; background: var(--muted); }
  .sx.mv::before { background: #ffc46b; }
  .sx.ad::before { background: #5fcf8e; }
  .sx.rm::before { background: #ff7b7b; }
  .sx.ch::before { background: #9fc2ff; }
  .sx.nt::before { background: #d7b8ff; }
  .sx.cr::before { background: #ddd; }
  .dsep { color: #5d626b; margin: 0 4px; }
  .rsl { display: block; color: #bfe9cf; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ths { display: flex; gap: 2px; margin-top: 4px; align-items: center; min-height: 17px; }
  .ths img, .ths i { width: 26px; height: 17px; border-radius: 2px; flex: none; object-fit: cover; background: #2a2d33; }
  .ths span { font-size: 10.5px; color: var(--muted); margin-left: 3px; }
  .ti.cp { background: #ffffff07; box-shadow: inset 0 0 0 1px #ffffff12; margin-top: 4px; padding-top: 8px; padding-bottom: 8px; }
  .ti.cp.on { background: #22324d; box-shadow: inset 3px 0 0 var(--queued); }
  .bm { position: relative; width: 16px; height: 18px; color: var(--queued); background: #1e1e1e; padding: 0 1px; margin-top: 1px; }
  .cpb { display: flex; gap: 10px; align-items: center; }
  .cov { width: 72px; height: 48px; border-radius: 3px; flex: none; display: block; overflow: hidden; background: #2a2d33; box-shadow: 0 2px 6px #0007; }
  .cov img { width: 100%; height: 100%; object-fit: cover; }
  .cpt { display: flex; flex-direction: column; gap: 1px; white-space: nowrap; overflow: hidden; }
  .cpt b { font-size: 13.5px; font-weight: 650; overflow: hidden; text-overflow: ellipsis; }
  .cpt .muted { font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; }
  .cpk { font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--queued); font-weight: 700; }
  .ti.und { padding-top: 2px; padding-bottom: 5px; }
  .ti.und .rail svg { position: relative; width: 14px; height: 14px; color: #8b8f98; background: #1e1e1e; margin-top: 1px; }
  .ul { font-size: 11.5px; color: #aeb3bc; border-bottom: 1px dashed #5d626b; }
  .ti.raw { padding: 3px 4px 3px 48px; align-items: center; gap: 6px; }
  .ti.sub { padding: 3px 4px 3px 48px; color: var(--muted); font-size: 11.5px; }
  .ti.sub[aria-busy="false"] { color: #9fc2ff; }
  .unread { font-style: italic; }
  .ti.raw .tm { width: 36px; flex: none; color: var(--muted); font-variant-numeric: tabular-nums; font-size: 11.5px; }
  .ti.raw .lb { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ti.raw .bmk { color: var(--queued); margin-right: 4px; }
  .ti.raw .oc { font-size: 10.5px; color: var(--muted); white-space: nowrap; }
  .ti.raw.off .lb { color: #a2a7b0; font-style: italic; }
  .more { width: 22px; height: 20px; border-radius: 4px; opacity: 0.3; flex: none; }
  .ti.raw:hover .more, .ti.raw:focus .more, .ti.raw.on .more { opacity: 1; }
  .more:hover { background: var(--hover); }
  .made .sum { color: var(--muted); }
  .rsl.named { color: var(--text); }
  .named .bmk { color: var(--queued); }
  .older { display: block; margin: 10px auto 4px; padding: 4px 14px; border-radius: 5px; border: 1px solid var(--line); }
  .older:hover:not(:disabled) { background: var(--hover); }
  .empty { margin: 14px 14px 4px 20px; color: var(--muted); line-height: 1.5; }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
</style>
