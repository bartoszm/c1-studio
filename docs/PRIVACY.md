# C1 Studio privacy policy

*Last updated: 2026-11-28*

C1 Studio runs on your computer. It has no account, no telemetry, no analytics and no
advertising, and its author receives nothing about you or your photos.

## What stays on your computer

Your Capture One catalogs, photo folders, the search index C1 Studio builds, your settings
and any API key you enter stay on your computer. Edits you make (ratings, colour tags,
keywords, captions, locations) are written only to your own catalog or photo files.

## What leaves it, and only when you ask

- **Describing photos with AI.** When you run *Describe*, C1 Studio sends small previews of
  the photos you picked, with the instructions shown in *Settings › AI*, to the provider you
  chose:
  - Anthropic's Claude API, with your API key ([Anthropic's privacy policy](https://www.anthropic.com/legal/privacy));
  - Claude Code, signed in with your Claude plan (same policy);
  - Gemini through Google's `agy` CLI, signed in with your Google account ([Google's privacy policy](https://policies.google.com/privacy)).

  Nothing is sent until you start a run, and the on-device model sends nothing at all.
- **Downloading the on-device model.** When you choose to download it, the model files come
  from Hugging Face (and, on Linux, the ONNX Runtime from the Python Package Index). Those
  requests carry no photo data.
- **The map**, while *Settings › Map › Use online map services* is on. Map tiles are loaded
  from [OpenFreeMap](https://openfreemap.org/) for the area you look at, and
  [Nominatim](https://nominatim.openstreetmap.org/) (OpenStreetMap) receives the text of a
  map search, a position whose address is shown, or a place named on a photo to put it on
  the map. With the setting off, the map and place lookups work offline and nothing is
  sent.

These services see your IP address, as any website does, and handle it under their own
policies.

## Contact

Questions: open an issue at <https://github.com/bartoszm/c1-studio/issues>.
