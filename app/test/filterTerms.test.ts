import { test } from "node:test";
import assert from "node:assert/strict";
import type { Collection, Filter } from "../src/lib/api.ts";
import { filterTerms, type TermsContext } from "../src/lib/filterTerms.ts";

const album = (id: string, name: string, kind: Collection["kind"] = "Album"): Collection => ({
  id, name, kind, parent: null, path: `Trips/${name}`, rule: null, system: false,
});
const ctx: TermsContext = {
  albums: new Map([["7", album("7", "Japan")], ["8", album("8", "", "Group")]]),
  trip: null,
  oneTile: false,
};
const terms = (filter: Filter, more: Partial<TermsContext> = {}) => filterTerms(filter, { ...ctx, ...more });

test("an empty filter has no terms", () => {
  assert.deepEqual(terms({}), []);
});

test("terms come field by field in the table's order, the search first", () => {
  assert.deepEqual(terms({ cameras: ["X-T5"], text: "tram" }).map((t) => t.key), ["text", "cameras"]);
});

test("the search and the rating say what they pick", () => {
  assert.deepEqual(terms({ text: "tram" }), [{ key: "text", what: "Search", text: "“tram”" }]);
  assert.deepEqual(terms({ rating: { Values: { min: 4 } } }), [{ key: "rating", text: "★ ≥ 4", stars: true }]);
  assert.deepEqual(terms({ rating: "None" }), [{ key: "rating", text: "unrated", stars: false }]);
});

test("each value of a list is a term, and dropping it leaves the rest", () => {
  const [a, b] = terms({ cameras: ["X-T5", "X100V"] });
  assert.deepEqual(a, { key: "cameras", what: "Camera", text: "X-T5", value: "X-T5", rest: ["X100V"] });
  assert.deepEqual(b.rest, ["X-T5"]);
  assert.equal(terms({ cameras: ["X-T5"] })[0].rest, undefined, "dropping the only one lets go of the field");
});

test("an excluded value is marked out", () => {
  assert.equal(terms({ makes_not: ["Fujifilm"] })[0].out, true);
});

test("colours keep their Values wrapper in what is left", () => {
  const [red] = terms({ color: { Values: ["Red", "Blue"] } });
  assert.deepEqual(red.rest, { Values: ["Blue"] });
  assert.equal(red.text, "red");
  assert.ok(red.dot);
});

test("a week stands for its month and year, a month for its year", () => {
  assert.deepEqual(terms({ year: 2024, month: "2024-03", week: "2024-W10" }).map((t) => t.key), ["week"]);
  assert.deepEqual(terms({ year: 2024, month: "2024-03" }).map((t) => t.key), ["month"]);
  assert.deepEqual(terms({ year: 2024 }), [{ key: "year", text: "2024" }]);
});

test("a trip shows its name when it is the one shown, else its dates", () => {
  const trip = { from: Date.UTC(2024, 2, 1), to: Date.UTC(2024, 2, 9) };
  assert.equal(terms({ trip }, { trip: "Japan" })[0].text, "Japan");
  assert.notEqual(terms({ trip })[0].text, "Japan");
});

test("albums show their names, a group says so, an unknown one its id", () => {
  const t = terms({ collections: ["7", "8", "9"] });
  assert.deepEqual(t.map((x) => x.text), ["Japan", "(unnamed) (group)", "9"]);
  assert.equal(t[0].title, "Trips/Japan");
});

test("keywords show their path", () => {
  assert.equal(terms({ keywords_under: ["Places|Japan"] })[0].text, "Places › Japan");
});

test("switches set elsewhere have no term", () => {
  assert.deepEqual(terms({ hidden: "Include", stacked: true, collapse_variants: true } as Filter), []);
});

test("the map's area says whether it is the picked tile", () => {
  const within = { min_lat: 0, max_lat: 1, min_lon: 0, max_lon: 1 };
  assert.equal(terms({ within }, { oneTile: true })[0].text, "one tile");
  assert.equal(terms({ within })[0].text, "area");
});
