// The film of preparing an exhibition (MP4 only): the `walls` clip at length, with the
// hang, a frame made in the library, a print's own mat, a trade of places applied to the
// story, and one wall at a time. See walls.mjs.
import { flow } from "./walls.mjs";

export default {
  name: "exhibition",
  title: "Projects: preparing an exhibition",
  run: (d) => flow(d, { long: true }),
};
