// The Projects tab's projects and versions: their names, the scope a pool change reaches,
// and what to tell the user of how each version took it. A project here is the app's own
// (a book, an exhibition, a photo story), never one of Capture One's projects, which are
// groups of albums.

import type { PhotoState, PoolOutcome, Project, Scope, VersionId, VersionStatus } from "./api";

/** The views over one version: its sequence, as book spreads, as exhibition walls. */
export type View = "sequence" | "spreads" | "walls";

export const STATUSES: { value: Exclude<VersionStatus, "unknown">; label: string }[] = [
  { value: "draft", label: "Draft" },
  { value: "review", label: "For review" },
  { value: "final", label: "Final" },
];

export function statusLabel(status: VersionStatus): string {
  return STATUSES.find((s) => s.value === status)?.label ?? "Unknown status";
}

/** Each version's name, by id. */
export function versionNames(project: Project): Map<VersionId, string> {
  return new Map(project.versions.map((v) => [v.id, v.meta.name || "Untitled version"]));
}

/** The versions besides `current` a change of scope `scope` reaches, in the project's order. */
export function reached(project: Project, current: VersionId, scope: Scope): VersionId[] {
  const others = project.versions.filter((v) => v.id !== current);
  if (scope === "this") return [];
  if (scope === "all") return others.filter((v) => v.meta.receives_pool_updates).map((v) => v.id);
  return others.filter((v) => scope.some.includes(v.id)).map((v) => v.id);
}

/** The scope, in words: "this version", "every version (3)", "this one and Version 2". */
export function scopeText(project: Project, current: VersionId, scope: Scope): string {
  const names = versionNames(project);
  const others = reached(project, current, scope);
  if (!others.length) return "this version only";
  if (scope === "all") return `all ${others.length + 1} versions taking pool updates`;
  return `this version and ${others.map((v) => names.get(v)).join(", ")}`;
}

/** A name for a copy of a version: "Version 1 (copy)", "Version 1 (copy 2)" when that is
 *  taken. */
export function copyName(project: Project, name: string): string {
  const taken = new Set(project.versions.map((v) => v.meta.name));
  const base = `${name} (copy)`;
  if (!taken.has(base)) return base;
  for (let n = 2; ; n++) if (!taken.has(`${name} (copy ${n})`)) return `${name} (copy ${n})`;
}

/** What to tell the user once a change to the pool was made: where photos were kept, as
 *  their sequence uses them, and where it could not go. Empty when there is nothing to say. */
export function outcomeText(outcomes: readonly PoolOutcome[], names: ReadonlyMap<VersionId, string>): string {
  const name = (v: VersionId) => names.get(v) ?? "a version";
  const parts: string[] = [];
  const kept = outcomes.filter((o) => o.kept.length);
  if (kept.length) {
    const n = new Set(kept.flatMap((o) => o.kept)).size;
    const where = kept.map((o) => name(o.version));
    const list = where.length > 1 ? `${where.slice(0, -1).join(", ")} and ${where.at(-1)}` : where[0];
    const uses = where.length > 1 ? "their sequences use" : "its sequence uses";
    parts.push(`${n === 1 ? "The photo was" : `${n} photos were`} kept in ${list}, where ${uses} ${n === 1 ? "it" : "them"}`);
  }
  for (const o of outcomes.filter((o) => o.error)) parts.push(`${name(o.version)} was left as it was: ${o.error}`);
  return parts.join(". ");
}

/** The versions that kept their own note on a photo: the change made can be pushed to
 *  them on purpose. */
export const conflicted = (outcomes: readonly PoolOutcome[]): VersionId[] => outcomes.filter((o) => o.conflicts.length).map((o) => o.version);

/** How many of the versions reached changed, besides the one the change was made in. */
export const reachedCount = (outcomes: readonly PoolOutcome[]): number => outcomes.slice(1).filter((o) => o.changed).length;

/** What a photo's state says on its tile; none for a photo shown as usual. */
export function stateText(state: PhotoState | undefined): string | null {
  switch (state) {
    case "Missing":
      return "Missing: no longer in the library";
    case "Trashed":
      return "In the catalog's trash";
    case "Binned":
      return "In the app's trash";
    case "Hidden":
      return "Hidden";
    case "Offline":
      return "Offline: the original is not reachable now";
    default:
      return null;
  }
}
