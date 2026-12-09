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

/// The longest reason shown, in characters, its `…` counted: twelve words are asked for.
pub const REASON_MAX: usize = 140;
/// The longest note shown: one sentence is asked for.
pub const NOTE_MAX: usize = 240;

/// The answer's own keys: where one of them is found in a string, the answer's JSON is.
const KEYS: [&str; 4] = ["frame", "reason", "note", "order"];

/// Makes what a model said fit to be shown: `reasons` per frame (frame `i + 1` at `i`) and
/// the `note`. A model sometimes slips into writing the rest of its answer inside one
/// string: a reason that reads `Arms outstretched."},{"frame":1,"reason":"Both faces…`
/// is valid JSON, and the schema holds, but the other frames' reasons are in it. Such a
/// string is cut where the answer's JSON begins (one of its keys, or an object boundary
/// `"},{`), and the reasons (and the note) found in what was cut go to their frames where
/// those have none. Quotes, colons and commas in plain words stay. Each text is kept short.
/// No answer is ever shown raw; answers kept before are mended this way when shown again,
/// and mending a mended answer changes nothing.
pub fn mend(reasons: &mut [String], note: &mut String) {
    let mut found: Vec<(i64, String)> = Vec::new();
    let mut found_note: Option<String> = None;
    for text in reasons.iter_mut().chain(std::iter::once(&mut *note)) {
        // Escaped twice (`\"frame\":`): read one level of escapes first, so the quotes in
        // the words (escaped once more) still read as quotes.
        let plain = if escaped_key(text) { unescape(text) } else { text.clone() };
        if let Some(at) = leak_start(&plain) {
            let (said, leaked) = plain.split_at(at);
            found.extend(leaked.split('{').filter_map(|part| Some((number(part, "frame")?, string(part, "reason")?))));
            if found_note.is_none() {
                found_note = string(leaked, "note");
            }
            *text = said.trim_end().to_owned();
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

/// Whether `text` holds one of the answer's keys escaped (`\"frame\":`).
fn escaped_key(text: &str) -> bool {
    KEYS.iter().any(|k| text.contains(&format!("\\\"{k}\\\"")))
}

/// `text` with one level of escapes read: `\"` a quote, `\\` a backslash.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some(next @ ('"' | '\\')) => out.push(next),
                Some(next) => {
                    out.push('\\');
                    out.push(next);
                }
                None => out.push('\\'),
            },
            (c, false) => out.push(c),
        }
    }
    out
}

/// Where the answer's JSON starts in a model's text: one of the answer's keys (`"frame":`,
/// also escaped) with what opens it before it (`"},{`, `{`, `,`, the closing quote of the
/// string it slipped into), or an object boundary (`"},{`). None in plain words, however
/// quoted: `labelled "keeper": sharp` and `he said "hi", "bye"` are words.
fn leak_start(text: &str) -> Option<usize> {
    let b = text.as_bytes();
    let space = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    for i in (0..b.len()).filter(|&i| b[i] == b'"') {
        // `i` is a quote, one byte: `i + 1` is a char boundary.
        let rest = &text[i + 1..];
        let key = KEYS.iter().any(|k| {
            rest.strip_prefix(k)
                .and_then(|r| r.strip_prefix("\\\"").or_else(|| r.strip_prefix('"')))
                .is_some_and(|r| r.trim_start().starts_with(':'))
        });
        if key {
            // Back over what opens it, and the quote that closed the words before it.
            let mut at = i;
            while at > 0
                && (b[at - 1].is_ascii_whitespace() || matches!(b[at - 1], b'{' | b'[' | b',' | b'}' | b']' | b'\\'))
            {
                at -= 1;
            }
            if at > 0 && b[at - 1] == b'"' {
                at -= 1;
                if at > 0 && b[at - 1] == b'\\' {
                    at -= 1;
                }
            }
            return Some(at);
        }
        let close = space(i + 1);
        if b.get(close) == Some(&b'}') {
            let comma = space(close + 1);
            if b.get(comma) == Some(&b',') && b.get(space(comma + 1)) == Some(&b'{') {
                return Some(if i > 0 && b[i - 1] == b'\\' { i - 1 } else { i });
            }
        }
    }
    None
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

/// The string `"key":` gives in `text`, its escapes read (`\"` is a quote in it); to the
/// end of `text` when it is not closed (the answer's last string, whose closing quote
/// ended the one it was in).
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

/// `text` on one line, cut where the answer's JSON starts, at most `max` characters with
/// its `…` (cut at a word). Kept as it is when it already is so.
fn tidy(text: &str, max: usize) -> String {
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(at) = leak_start(&text) {
        text.truncate(at);
        text.truncate(text.trim_end().len());
    }
    if text.chars().count() <= max {
        return text;
    }
    let cut: String = text.chars().take(max - 1).collect();
    let cut = match cut.rfind(' ') {
        Some(space) if cut[..space].chars().count() > max / 2 => &cut[..space],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation()))
}

/// What can be read of a reply to the question about frames that is no JSON object: one
/// cut off before its end is read as far as it went, if its `order` is complete.
#[derive(Debug, PartialEq)]
pub enum Salvaged {
    /// The answer as far as it went: the whole `order`, the frames' reasons given in full,
    /// and a note that it was cut off.
    Read(Value),
    /// It was cut off before its order was complete: no order to show.
    CutOff,
    /// No object was begun.
    NoJson,
}

/// Said in place of the note of an answer cut off.
pub const CUT_OFF: &str = "The answer was cut off before its end: some frames have no reason.";

/// Reads a reply to the question about frames that was cut off before its end, as far as
/// it went, for Best of… only (a description cut off is not read: it is asked again).
/// Kept are the values given in full at the top of the object (`order` among them, never
/// a part of it: a part of an order would read as a whole one) and the frames given in
/// full; the note says it was cut off. One pass over the text.
pub fn salvage(text: &str) -> Salvaged {
    // The object that is begun and never closed, prose braces before it skipped.
    let b = text.as_bytes();
    let (mut start, mut depth, mut quoted, mut escaped) = (None, 0usize, false, false);
    for (i, &c) in b.iter().enumerate() {
        if depth == 0 {
            if c == b'{' {
                (start, depth, quoted, escaped) = (Some(i), 1, false, false);
            }
            continue;
        }
        match c {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            _ => {}
        }
    }
    let Some(start) = start.filter(|_| depth > 0) else { return Salvaged::NoJson };
    let text = &text[start..];
    // Where it could be cut, and the brackets then left open: between the top level's
    // values, and between the frames given in full.
    let mut cuts: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut open: Vec<u8> = Vec::new();
    let (mut quoted, mut escaped, mut began, mut key) = (false, false, 0, "");
    for (i, &c) in text.as_bytes().iter().enumerate() {
        match c {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' if !quoted => (quoted, began) = (true, i + 1),
            b'"' => {
                quoted = false;
                // A string at the top level: a key (or a value, never followed by a bracket).
                if open.len() == 1 {
                    key = &text[began..i];
                }
            }
            _ if quoted => {}
            b'{' => open.push(b'}'),
            b'[' => open.push(b']'),
            b'}' | b']' => {
                if open.pop() != Some(c) {
                    return Salvaged::CutOff;
                }
                if open.len() == 1 || (open.len() == 2 && key == "frames" && c == b'}') {
                    cuts.push((i + 1, open.clone()));
                }
            }
            b',' if open.len() == 1 || (open.len() == 2 && key == "frames") => cuts.push((i, open.clone())),
            _ => {}
        }
    }
    let read = cuts.iter().rev().take(8).find_map(|(at, open)| {
        let closed: String = text[..*at].chars().chain(open.iter().rev().map(|&c| c as char)).collect();
        serde_json::from_str::<Value>(&closed).ok().filter(|v| v["order"].as_array().is_some_and(|o| !o.is_empty()))
    });
    match read {
        Some(mut value) => {
            if value["note"].as_str().is_none_or(|n| n.trim().is_empty()) {
                value["note"] = Value::String(CUT_OFF.to_owned());
            }
            Salvaged::Read(value)
        }
        None => Salvaged::CutOff,
    }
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
        assert!(v.reasons.iter().all(|r| leak_start(r).is_none()));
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
        assert!(reasons[2].ends_with("word…") && reasons[2].chars().count() <= REASON_MAX, "{}", reasons[2]);
        assert_eq!(reasons[3].chars().count(), REASON_MAX);
        assert_eq!(note, "");
        let mut note = "A long note. ".repeat(40);
        mend(&mut [], &mut note);
        assert!(note.ends_with('…') && note.chars().count() <= NOTE_MAX && note.chars().count() > REASON_MAX, "{note}");
    }

    /// Words a model may well write, with quotes, colons and commas: none is JSON.
    const WORDS: [&str; 6] = [
        r#"labelled "keeper": sharp, eyes open"#,
        r#"he said "hi", "bye""#,
        r#"tags "sharp", "open eyes""#,
        r#"the "peace"} sign, {braces} too"#,
        "Ręce w górze, „ostro”: twarz \"ostra\": tak",
        "眼睛睁开: \"最好\", 手势清晰",
    ];

    #[test]
    fn quotes_colons_and_commas_in_words_stay() {
        let mut reasons: Vec<String> = WORDS.iter().map(|w| (*w).to_owned()).collect();
        let mut note = r#"Frame 2: "the one", clearly"#.to_owned();
        mend(&mut reasons, &mut note);
        assert_eq!(reasons, WORDS);
        assert_eq!(note, r#"Frame 2: "the one", clearly"#);
    }

    #[test]
    fn a_leak_in_other_words_and_quotes_in_a_leaked_reason_are_read() {
        // Not English: the cut falls on a char boundary, and the words stay whole.
        let mut reasons =
            vec![r#"Ręce w górze."},{"frame":2,"reason":"Oczy zamknięte, żółć"#.to_owned(), String::new()];
        mend(&mut reasons, &mut String::new());
        assert_eq!(reasons, ["Ręce w górze.", "Oczy zamknięte, żółć"]);
        // A quote in a leaked reason is escaped in it: it is read as a quote, not its end.
        let answer: Value = serde_json::from_str(
            r#"{"order": [1, 2], "frames": [{"frame": 1, "reason": "sharp\"},{\"frame\":2,\"reason\":\"the \\\"peace\\\" sign"}], "note": "x"}"#,
        )
        .unwrap();
        assert_eq!(read(&answer, 2).unwrap().reasons, ["sharp", r#"the "peace" sign"#]);
        // Escaped twice, the quote is escaped once more.
        let mut reasons =
            vec![r#"best \"gesture\"\"},{\"frame\":2,\"reason\":\"the \\\"peace\\\" sign"#.to_owned(), String::new()];
        mend(&mut reasons, &mut String::new());
        assert_eq!(reasons, [r#"best "gesture""#, r#"the "peace" sign"#]);
    }

    #[test]
    fn mending_a_mended_answer_changes_nothing() {
        let answer: Value = serde_json::from_str(LEAKED).unwrap();
        let leaked: Vec<String> =
            answer["frames"].as_array().unwrap().iter().map(|f| f["reason"].as_str().unwrap().to_owned()).collect();
        let inputs: Vec<(Vec<String>, String)> = vec![
            (leaked, String::new()),
            (WORDS.iter().map(|w| (*w).to_owned()).collect(), "Clear.".to_owned()),
            (vec!["word ".repeat(60), "a".repeat(300), "ż ".repeat(200)], "A long note. ".repeat(40)),
            (
                vec![
                    r#"eyes open"}, {"frame": 1, "reason": "eyes closed"}], "note": "An easy one."#.to_owned(),
                    String::new(),
                ],
                String::new(),
            ),
            (
                vec![r#"best gesture\"},{\"frame\":2,\"reason\":\"hand"#.to_owned(), String::new()],
                r#"{"note": "x"}"#.to_owned(),
            ),
        ];
        for (mut reasons, mut note) in inputs {
            mend(&mut reasons, &mut note);
            let (once, once_note) = (reasons.clone(), note.clone());
            mend(&mut reasons, &mut note);
            assert_eq!((reasons, note), (once, once_note));
        }
    }

    #[test]
    fn an_answer_cut_off_is_read_only_with_its_whole_order() {
        let cut = "Here:\n```json\n{\"order\": [2, 1, 3], \"frames\": [{\"frame\": 2, \"reason\": \"sharp, eyes open\"}, \
                   {\"frame\": 1, \"reason\": \"eyes clo";
        let Salvaged::Read(value) = salvage(cut) else { panic!("{:?}", salvage(cut)) };
        assert_eq!(
            value,
            json!({"order": [2, 1, 3], "frames": [{"frame": 2, "reason": "sharp, eyes open"}], "note": CUT_OFF})
        );
        let v = read(&value, 3).unwrap();
        assert_eq!(
            (v.order, v.reasons, v.note.as_str()),
            (vec![1, 0, 2], vec![String::new(), "sharp, eyes open".into(), String::new()], CUT_OFF)
        );
        // Cut in its order: a part of an order would read as the whole of it.
        assert_eq!(salvage("{\"order\": [3, 1"), Salvaged::CutOff);
        assert_eq!(salvage("{\"frames\": [{\"frame\": 1, \"reason\": \"x\"}], \"order\": [2"), Salvaged::CutOff);
        // Its note kept where it came before the cut; braces in prose before it skipped.
        let Salvaged::Read(value) = salvage("Use {curly} braces. {\"note\": \"Close.\", \"order\": [1, 2], \"fra")
        else {
            panic!()
        };
        assert_eq!(value, json!({"note": "Close.", "order": [1, 2]}));
        assert_eq!(salvage("no json here"), Salvaged::NoJson);
        assert_eq!(salvage("{\"order\": [1]} closed"), Salvaged::NoJson);
    }

    #[test]
    fn the_schema_asks_for_the_order_and_a_reason_per_frame() {
        let schema = schema();
        assert_eq!(schema["required"], json!(["order", "frames", "note"]));
        assert_eq!(schema["properties"]["frames"]["items"]["required"], json!(["frame", "reason"]));
        assert!(system().contains("order taken"));
    }
}
