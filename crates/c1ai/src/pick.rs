//! Which frame of a group of alike photos to keep, asked of a model that sees them
//! together: the frames of a burst differ in what a measure cannot see (an expression, a
//! gesture, where a passer-by stands), and only side by side. The model orders the frames
//! and says in a few words what sets each apart; the photographer still chooses.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::AiError;

/// Bumped when the question changes: an answer to another version is asked for again.
pub const VERSION: u32 = 1;

/// The most frames one question holds: more, and each is too small to judge.
pub const MAX_FRAMES: usize = 16;

/// What is asked about: how many frames, of what kind of group, and how they are shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickAsk {
    pub frames: usize,
    pub kind: Frames,
    /// The frames are cells of one contact sheet, numbered in their corners; else each is
    /// an image of its own, in order.
    pub sheet: bool,
}

/// What kind of group the frames are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frames {
    /// A burst: frames moments apart.
    Burst,
    /// The same moment saved more than once.
    Twice,
    /// Photos the photographer picked to compare, of one moment or not.
    Chosen,
}

/// What the model comparing frames is told.
pub fn system() -> String {
    "You help a photographer choose which frame to keep from a group of photos that look alike: a burst, or the same \
moment saved twice. You see every frame of the group, numbered from 1 in the order taken.

Compare the frames with each other, not against an ideal photo: what differs between them is all that matters. \
Look, most important first, at the moment (expressions, open eyes, a gesture or a moving subject at its peak, where \
passers-by stand), the composition (where the subject sits, limbs or heads cut by the frame, the horizon, clutter at \
the edges), the mood and the light, and last the technical side (focus on the subject, motion blur, exposure).

Order all the frames from the one to keep to the one to drop first. For each frame give one reason of at most twelve \
words that names what sets it apart from the others (\"eyes closed\", \"hand hides the face\", \"best gesture, \
slightly soft\"); when two frames cannot be told apart, say so rather than invent a difference. In note, say in one \
sentence how clear the choice is. The reasons are shown to the photographer beside each frame: plain words, no \
frame numbers in them."
        .to_string()
}

/// The user message: what the frames are and how they are shown.
pub fn message(ask: &PickAsk) -> String {
    // A burst and a moment saved twice are asked about as they always were: the answers
    // kept stand (see [`VERSION`]).
    let kind = match ask.kind {
        Frames::Burst => "a burst, in the order taken",
        Frames::Twice => "one moment saved more than once",
        Frames::Chosen => "photos the photographer picked to compare, in the order taken; they need not be one moment",
    };
    let shown = if ask.sheet {
        "They are the cells of the contact sheet, each numbered in its top left corner."
    } else {
        "Each image is one frame, in order: the first image is frame 1."
    };
    format!("{} frames of {kind}. {shown} Which should be kept?", ask.frames)
}

pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "order": {"type": "array", "items": {"type": "integer"}},
            "frames": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {"frame": {"type": "integer"}, "reason": {"type": "string"}},
                    "required": ["frame", "reason"],
                    "additionalProperties": false
                }
            },
            "note": {"type": "string"}
        },
        "required": ["order", "frames", "note"],
        "additionalProperties": false
    })
}

/// A model's order of a group's frames.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Verdict {
    /// The frames from 0, the one to keep first: every frame once.
    pub order: Vec<usize>,
    /// Why, per frame in the frames' own order; empty where the model gave none.
    pub reasons: Vec<String>,
    pub note: String,
}

#[derive(Deserialize)]
struct RawFrame {
    frame: i64,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
struct RawVerdict {
    #[serde(default)]
    order: Vec<i64>,
    #[serde(default)]
    frames: Vec<RawFrame>,
    #[serde(default)]
    note: String,
}

/// Reads the answer about `frames` frames. Numbers that name no frame and repeats are
/// dropped; frames the order leaves out follow in their own order. An order that names
/// no frame at all is no answer.
pub fn read(answer: &Value, frames: usize) -> Result<Verdict, AiError> {
    let raw: RawVerdict = serde_json::from_value(answer.clone()).map_err(|e| AiError::BadReply(e.to_string()))?;
    let index = |n: i64| n.checked_sub(1).and_then(|n| usize::try_from(n).ok()).filter(|&i| i < frames);
    let mut order: Vec<usize> = Vec::with_capacity(frames);
    for i in raw.order.into_iter().filter_map(index) {
        if !order.contains(&i) {
            order.push(i);
        }
    }
    if order.is_empty() {
        return Err(AiError::BadReply("the answer orders none of the frames".into()));
    }
    order.extend((0..frames).filter(|i| !order.contains(i)).collect::<Vec<_>>());
    let mut reasons = vec![String::new(); frames];
    for frame in raw.frames {
        if let Some(i) = index(frame.frame)
            && reasons[i].is_empty()
        {
            reasons[i] = frame.reason;
        }
    }
    let mut note = raw.note;
    mend(&mut reasons, &mut note);
    Ok(Verdict { order, reasons, note })
}

/// The longest reason shown, in characters: twelve words are asked for.
const REASON_MAX: usize = 140;
/// The longest note shown: one sentence is asked for.
const NOTE_MAX: usize = 240;

/// Makes what a model said fit to be shown: `reasons` per frame (frame `i + 1` at `i`) and
/// the `note`. A model sometimes slips into writing the rest of its answer inside one
/// string: a reason that reads `Arms outstretched."},{"frame":1,"reason":"Both faces…`
/// is valid JSON, and the schema holds, but the other frames' reasons are in it. Such a
/// string is cut where the JSON begins, and the reasons (and the note) found in what was
/// cut go to their frames where those have none. What still looks like JSON is cut off,
/// and each text is kept short: no answer is ever shown raw. Answers kept before are
/// mended this way when shown again.
pub fn mend(reasons: &mut [String], note: &mut String) {
    let mut found: Vec<(i64, String)> = Vec::new();
    let mut found_note: Option<String> = None;
    for text in reasons.iter_mut().chain(std::iter::once(&mut *note)) {
        let plain = text.replace("\\\"", "\"");
        if let Some(at) = leak_start(&plain) {
            let (said, leaked) = plain.split_at(at);
            found.extend(leaked.split('{').filter_map(|part| Some((number(part, "frame")?, string(part, "reason")?))));
            if found_note.is_none() {
                found_note = string(leaked, "note");
            }
            *text = said.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\\' | ',')).to_owned();
        }
    }
    for (frame, reason) in found {
        if let Some(slot) = frame.checked_sub(1).and_then(|i| usize::try_from(i).ok()).and_then(|i| reasons.get_mut(i))
            && slot.trim().is_empty()
        {
            *slot = reason;
        }
    }
    if note.trim().is_empty()
        && let Some(said) = found_note
    {
        *note = said;
    }
    for reason in reasons.iter_mut() {
        *reason = tidy(reason, REASON_MAX);
    }
    *note = tidy(note, NOTE_MAX);
}

/// Where JSON starts in a model's text: an object opened (`{"`), a string closed before a
/// brace or bracket (`"}`, `"]`) or before another string (`", "`), or one of the
/// answer's own keys (`"frame":`). None in plain words.
fn leak_start(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let after_space = |mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    let mut first = None;
    for (i, &b) in bytes.iter().enumerate() {
        let leak = match b {
            b'{' => bytes.get(after_space(i + 1)) == Some(&b'"'),
            b'"' => {
                let next = after_space(i + 1);
                match bytes.get(next) {
                    Some(b'}' | b']') => true,
                    Some(b',') => matches!(bytes.get(after_space(next + 1)), Some(b'"' | b'{')),
                    Some(b':') => {
                        let key = text[..i].rfind('"').map(|open| &text[open + 1..i]);
                        matches!(key, Some("frame" | "reason" | "note" | "order"))
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if leak {
            // A key's opening quote, not its closing one, is where the JSON starts.
            let start = if b == b'"' && bytes.get(after_space(i + 1)) == Some(&b':') {
                text[..i].rfind('"').unwrap_or(i)
            } else {
                i
            };
            first = Some(start);
            break;
        }
    }
    first
}

/// Where the value of `"key":` starts in `text`, its spaces skipped.
fn value_of<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let quoted = format!("\"{key}\"");
    let at = text.find(&quoted)? + quoted.len();
    text[at..].trim_start().strip_prefix(':').map(str::trim_start)
}

/// The whole number `"key":` gives in `text`.
fn number(text: &str, key: &str) -> Option<i64> {
    let value = value_of(text, key)?;
    let end = value.find(|c: char| !c.is_ascii_digit() && c != '-').unwrap_or(value.len());
    value[..end].parse().ok()
}

/// The string `"key":` gives in `text`, its escapes read; to the end of `text` when it is
/// not closed (the answer's last string, whose closing quote ended the one it was in).
fn string(text: &str, key: &str) -> Option<String> {
    let mut chars = value_of(text, key)?.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n' | 't' | 'r') => out.push(' '),
                Some(other) => out.push(other),
                None => break,
            },
            c => out.push(c),
        }
    }
    let out = out.trim();
    (!out.is_empty()).then(|| out.to_owned())
}

/// `text` on one line, what still looks like JSON cut off, at most `max` characters (cut
/// at a word, with an ellipsis).
fn tidy(text: &str, max: usize) -> String {
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(at) = ["{\"", "\":", "\"}", "[{"].iter().filter_map(|p| text.find(p)).min() {
        text.truncate(at);
        text = text.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | ',' | '{' | '[')).to_owned();
    }
    if text.chars().count() <= max {
        return text;
    }
    let cut: String = text.chars().take(max).collect();
    let cut = match cut.rfind(' ') {
        Some(space) if space > max / 2 => &cut[..space],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_says_what_the_frames_are_and_how_they_are_shown() {
        let burst = message(&PickAsk { frames: 5, kind: Frames::Burst, sheet: true });
        assert!(burst.starts_with("5 frames of a burst"));
        assert!(burst.contains("contact sheet"));
        let twice = message(&PickAsk { frames: 2, kind: Frames::Twice, sheet: false });
        assert!(twice.contains("saved more than once") && twice.contains("first image is frame 1"));
        let chosen = message(&PickAsk { frames: 4, kind: Frames::Chosen, sheet: false });
        assert!(
            chosen.starts_with("4 frames of photos the photographer picked")
                && chosen.contains("need not be one moment")
        );
    }

    #[test]
    fn an_answer_becomes_an_order_of_every_frame_with_its_reasons() {
        let answer = json!({
            "order": [3, 1, 2],
            "frames": [{"frame": 1, "reason": " eyes closed "}, {"frame": 3, "reason": "best gesture"}],
            "note": " Clear. "
        });
        let v = read(&answer, 3).unwrap();
        assert_eq!(v.order, [2, 0, 1]);
        assert_eq!(v.reasons, ["eyes closed", "", "best gesture"]);
        assert_eq!(v.note, "Clear.");
    }

    #[test]
    fn frames_that_do_not_exist_and_repeats_go_and_those_left_out_follow() {
        let answer = json!({"order": [2, 9, 2, 0, -1, i64::MIN], "frames": [{"frame": 7, "reason": "x"}], "note": ""});
        let v = read(&answer, 4).unwrap();
        assert_eq!(v.order, [1, 0, 2, 3]);
        assert!(v.reasons.iter().all(String::is_empty));
    }

    #[test]
    fn an_answer_that_orders_nothing_is_no_answer() {
        assert!(matches!(read(&json!({"order": [], "frames": [], "note": ""}), 3), Err(AiError::BadReply(_))));
        assert!(matches!(read(&json!({"order": [8]}), 3), Err(AiError::BadReply(_))));
        assert!(matches!(read(&json!("no"), 3), Err(AiError::BadReply(_))));
    }

    /// An answer as Claude gave it in 0.12.0 (the frames' reasons after the first written
    /// inside it): valid JSON, and the schema holds.
    const LEAKED: &str = r#"{"order": [5, 1, 11, 3], "frames": [{"frame": 5, "reason": "Arms outstretched mid-dance, face sharp, full figures, clean scene.\"},{\"frame\":1,\"reason\":\"Both faces visible, smiling, hands joined; static, less energy.\"},{\"frame\":11,\"reason\":\"Dynamic spin, faces turned toward each other; heavier blur.\"},{\"frame\":3,\"reason\":\"Back to the camera"}], "note": "Frame 5 is the clear pick."}"#;

    #[test]
    fn reasons_written_inside_another_go_back_to_their_frames() {
        let answer: Value = serde_json::from_str(LEAKED).unwrap();
        assert!(answer["frames"][0]["reason"].as_str().unwrap().contains(r#""},{"frame":1"#), "the shape seen");
        let v = read(&answer, 12).unwrap();
        assert_eq!(v.order[..4], [4, 0, 10, 2]);
        assert_eq!(v.reasons[4], "Arms outstretched mid-dance, face sharp, full figures, clean scene.");
        assert_eq!(v.reasons[0], "Both faces visible, smiling, hands joined; static, less energy.");
        assert_eq!(v.reasons[10], "Dynamic spin, faces turned toward each other; heavier blur.");
        assert_eq!(v.reasons[2], "Back to the camera");
        assert_eq!(v.note, "Frame 5 is the clear pick.");
        assert!(v.reasons.iter().all(|r| !r.contains('"') && !r.contains('{')), "{:?}", v.reasons);
    }

    #[test]
    fn a_note_written_inside_the_last_reason_is_the_note() {
        let answer = json!({
            "order": [2, 1],
            "frames": [{"frame": 2, "reason": "eyes open\"}, {\"frame\": 1, \"reason\": \"eyes closed\"}], \"note\": \"An easy one."}],
            "note": ""
        });
        let v = read(&answer, 2).unwrap();
        assert_eq!(v.reasons, ["eyes closed", "eyes open"]);
        assert_eq!(v.note, "An easy one.");
        // Its own reason is kept over one found in another.
        let answer = json!({
            "order": [1, 2],
            "frames": [{"frame": 1, "reason": "sharp\"},{\"frame\":2,\"reason\":\"from the leak"}, {"frame": 2, "reason": "its own"}],
            "note": "x"
        });
        assert_eq!(read(&answer, 2).unwrap().reasons, ["sharp", "its own"]);
    }

    #[test]
    fn a_reason_escaped_twice_or_all_json_is_mended_too() {
        let mut reasons =
            vec![r#"best gesture\"},{\"frame\":2,\"reason\":\"hand hides the face"#.to_owned(), String::new()];
        let mut note = r#"{"note": "Clear."}"#.to_owned();
        mend(&mut reasons, &mut note);
        assert_eq!(reasons, ["best gesture", "hand hides the face"]);
        assert_eq!(note, "Clear.");
        let mut reasons = vec![r#"{"frame": 2, "reason": "only JSON"}"#.to_owned(), String::new()];
        let mut note = String::new();
        mend(&mut reasons, &mut note);
        assert_eq!(reasons, ["", "only JSON"]);
    }

    #[test]
    fn plain_words_stay_and_long_ones_are_cut_short() {
        let mut reasons = vec![
            r#"the "peace" sign, eyes open"#.to_owned(),
            "  over\n two lines  ".to_owned(),
            "word ".repeat(60),
            "a".repeat(300),
        ];
        let mut note = String::new();
        mend(&mut reasons, &mut note);
        assert_eq!(reasons[0], r#"the "peace" sign, eyes open"#);
        assert_eq!(reasons[1], "over two lines");
        assert!(reasons[2].ends_with("word…") && reasons[2].chars().count() <= REASON_MAX + 1, "{}", reasons[2]);
        assert_eq!(reasons[3].chars().count(), REASON_MAX + 1);
        assert_eq!(note, "");
    }

    #[test]
    fn the_schema_asks_for_the_order_and_a_reason_per_frame() {
        let schema = schema();
        assert_eq!(schema["required"], json!(["order", "frames", "note"]));
        assert_eq!(schema["properties"]["frames"]["items"]["required"], json!(["frame", "reason"]));
        assert!(system().contains("order taken"));
    }
}
