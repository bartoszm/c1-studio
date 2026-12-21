[← All features](../FEATURES.md) · Map and places

# Find where photos were taken

*New in 0.9.0.* **Locate**, in the AI tab, asks the model only where a photo was taken:
the place level by level with how likely each is, a position with how far off it may be,
and the landmark or clues it rests on. The catalog helps: the photos with GPS taken before
and after, the places written on photos around it, its trip and home. A guess the
photographer could not have reached in time is held down. Photos taken one after another
at one place go as one scene, on one sheet, and are placed together. Only photos with no
position of their own are located; real GPS is never touched.

**AI guesses** on the map shows each guess as a purple pin with a circle as wide as it may
be off. Click one to accept or reject it, or drag it to where the photo really was. A
landmark recognised for certain becomes the photo's own position; anything less is marked
≈ and stays on the map where the guess put it.

- **Why a photo wasn't placed:** the card says *No place found* with the model's reason, the
  landmark and clues it saw; a photo placed in part says what kept the rest open. The run's
  log gives one line per photo, sheet or scene, and `events.log` each photo's reason and
  clues. An answer in prose is quoted rather than reported as unreadable.
- **Whole scenes:** a scene's card opens to show all its photos, not just the first nine.
- **Show on map** from a card opens the map on the guess with the card's photos picked: a
  guess to review at its pin, its card open to accept, reject or drag; a reviewed one at
  the area of its position; one with no position at the place it names.
- **AI-placed positions** accepted as approximate show in their own violet, clustered apart
  from GPS, or not at all (*Settings › Map*); the map's note counts them either way.

[In the guide: Describing photos with AI](../GUIDE.md#describing-photos-with-ai)

---

[← All features](../FEATURES.md)
