[← All features](../FEATURES.md) · AI

# Describe photos with AI

Pick photos and the **AI** tab asks a vision model about them: Claude (with an API key, or
on your Claude plan through Claude Code) or Gemini (through agy, on your Google account).
Each photo comes back as a card to review: a caption, a headline, keywords chosen from your
own vocabulary and a few new ones, a rating, and the place level by level with how likely
each is. Tick what fits and accept it; it becomes edits in the queue like any of yours, and
what the photo already has is replaced only when you tick it. Gemini can take contact
sheets of 36 photos in one call for a quick first pass, and **Details** shows each call as
it goes, down to the sheet that was sent.

*New in 0.11.0:* keywords from a model on your own computer. SigLIP 2, downloaded once,
looks at each photo in about a quarter of a second, with no account, no cost and no photo
leaving the machine. It offers keywords only. *Learn from the rest* has it look once at the
photos you keyworded by hand; a photo is then offered the keywords of the keyworded photos
most like it, so it comes to know your names, places and private words.

![Describing four photos with Claude, the cards, and one accepted into the edit queue](../media/features/ai.gif)

[In the guide: Describing photos with AI](../GUIDE.md#describing-photos-with-ai)

---

[← All features](../FEATURES.md) · Next in AI: [Correct the AI, and teach it](correct-the-ai-and-teach-it.md)
