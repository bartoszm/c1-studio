//! Gemini through the Antigravity CLI (`agy --print`), signed in with a Google account:
//! the same prompt and fields as [`crate::claude`], counted against the account's quota
//! rather than billed per token. The photo goes to agy as a file it reads; the answer
//! comes back in the JSON envelope's `response`, as a fenced JSON block (agy's own
//! `--json-schema` was seen to answer `{}`, so the schema is part of the prompt).
//!
//! It can also describe a contact sheet ([`c1image::contact_sheet`]): up to 36 numbered
//! photos in one call, each answer carrying its number.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::claude::Options;
use crate::pick::Salvaged;
use crate::{
    AiError, Brief, Failed, PhotoRequest, Progress, RawAnswer, Reply, RunRecord, SheetReply, SheetRequest, Step,
    VisionProvider, Vocabulary, tell, validate, with_said,
};

/// An answer with no JSON in it: what the model said instead, so a prose reply ("I cannot
/// tell where this was taken…") reaches the log rather than just that it was unreadable.
fn no_json(response: &str) -> AiError {
    AiError::BadReply(with_said("no JSON answer", response))
}

/// How long one call may take: a sheet of 36 photos takes a minute or two.
const CALL_TIMEOUT: Duration = Duration::from_secs(10 * 60);

pub const DEFAULT_MODEL: &str = "gemini-3.8-flash-low";

/// Tries per call: an answer that broke off (a sheet's especially) mostly comes the next time.
const ATTEMPTS: u32 = 3;

/// Where agy is: on `PATH`, else where its installer puts it.
pub fn find() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "agy.exe" } else { "agy" };
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(exe));
    let local = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("agy").join("bin").join(exe));
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|home| PathBuf::from(home).join(".local").join("bin").join(exe));
    on_path.chain(local).chain(home).find(|p| p.is_file())
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(std::env::temp_dir());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// How long `agy models` may take: offline, it would wait on the network.
const MODELS_TIMEOUT: Duration = Duration::from_secs(20);

/// The Gemini models agy offers (`agy models`), id and name.
pub fn models(program: &Path) -> Result<Vec<(String, String)>, AiError> {
    let mut child = command(program)
        .arg("models")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AiError::Cli(format!("agy: {e}")))?;
    let mut stdout = child.stdout.take().expect("piped");
    let read = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < MODELS_TIMEOUT => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AiError::Network("agy did not list its models in time".into()));
            }
        }
    }
    let models = parse_models(&read.join().unwrap_or_default());
    if models.is_empty() {
        return Err(AiError::BadReply("agy listed no Gemini models: is it signed in?".into()));
    }
    Ok(models)
}

fn parse_models(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(id, name)| (id.trim().to_string(), name.trim().to_string()))
        .filter(|(id, _)| id.starts_with("gemini"))
        .collect()
}

/// Identifies the prompt and schema agy is sent: Claude's, asked for in the prompt, one
/// photo at a time or as a sheet. A photo described one way is not taken as described
/// the other.
pub fn prompt_hash(brief: &Brief, sheets: bool) -> u64 {
    let text = format!("agy {sheets} {}", crate::prompt_hash(brief));
    xxhash_rust::xxh3::xxh3_64(text.as_bytes())
}

/// The reply agy prints with `--output-format json`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Envelope {
    status: String,
    response: String,
    error: Option<Value>,
    usage: Usage,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Usage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
}

pub struct Agy {
    program: PathBuf,
    options: Options,
    system: String,
    schema: String,
    prompt: u64,
    sheets: bool,
    vocabulary: Vocabulary,
}

impl Agy {
    /// `sheets`: photos go as contact sheets ([`VisionProvider::describe_sheet`]).
    pub fn new(program: PathBuf, options: Options, brief: &Brief, vocabulary: Vocabulary, sheets: bool) -> Self {
        Agy {
            program,
            options,
            system: crate::system_prompt(brief),
            schema: crate::schema(brief).to_string(),
            prompt: prompt_hash(brief, sheets),
            sheets,
            vocabulary,
        }
    }

    /// agy for a question about one image ([`Agy::ask_image`]): `system` and the answer's
    /// shape `schema` stand for the description prompt.
    pub fn asking(program: PathBuf, options: Options, system: &str, schema: &Value) -> Self {
        Agy {
            program,
            options,
            system: system.to_string(),
            schema: schema.to_string(),
            prompt: 0,
            sheets: false,
            vocabulary: Vocabulary::default(),
        }
    }

    /// One question about the image in `jpeg`, answered in the shape the instance was made
    /// with. Returns the answer and the call's record (counted against the plan: no cost);
    /// a call answered with no JSON fails with its record.
    pub fn ask_image(&self, text: &str, jpeg: &[u8]) -> Result<(Value, RunRecord), Failed> {
        let prompt = |image: &Path| {
            format!("{}\n\nRead the image at {}.\n{text}\n\n{}", self.system, image.display(), self.shape())
        };
        let (envelope, stdout, millis) = self.call_again(&prompt, jpeg, &None)?;
        self.asked(&envelope, stdout, millis)
    }

    /// [`Agy::ask_image`] for the question about frames ([`crate::pick`]): an answer cut off
    /// before its end is read as far as it went when its order is whole
    /// ([`crate::pick::salvage`]), and fails as cut off when it is not.
    pub fn ask_frames(&self, text: &str, jpeg: &[u8]) -> Result<(Value, RunRecord), Failed> {
        let prompt = |image: &Path| {
            format!("{}\n\nRead the image at {}.\n{text}\n\n{}", self.system, image.display(), self.shape())
        };
        let (envelope, stdout, millis) = self.call_again(&prompt, jpeg, &None)?;
        self.asked_frames(&envelope, stdout, millis)
    }

    /// The answer in a question's envelope (`stdout` is all agy printed), and the call's record.
    fn asked(&self, envelope: &Envelope, stdout: String, millis: u64) -> Result<(Value, RunRecord), Failed> {
        match extract_json(&envelope.response) {
            Some(answer) => Ok((answer, self.record(&envelope.usage, millis, envelope.response.clone()))),
            None => Err(Failed {
                error: no_json(&envelope.response),
                record: Some(Box::new(self.record(&envelope.usage, millis, stdout))),
            }),
        }
    }

    /// [`Agy::asked`] for the question about frames.
    fn asked_frames(&self, envelope: &Envelope, stdout: String, millis: u64) -> Result<(Value, RunRecord), Failed> {
        let error = match self.asked(envelope, stdout, millis) {
            Err(failed) => failed,
            answered => return answered,
        };
        match crate::pick::salvage(&envelope.response) {
            Salvaged::Read(answer) => Ok((answer, self.record(&envelope.usage, millis, envelope.response.clone()))),
            Salvaged::CutOff => Err(Failed { error: AiError::Truncated, ..error }),
            Salvaged::NoJson => Err(error),
        }
    }

    fn args(&self, prompt: &str, dir: &Path) -> Vec<String> {
        let mut args: Vec<String> =
            vec!["--print".into(), prompt.into(), "--add-dir".into(), dir.display().to_string()];
        args.extend(["--model".into(), self.options.model.clone(), "--output-format".into(), "json".into()]);
        args.extend([
            "--print-timeout".into(),
            format!("{}s", CALL_TIMEOUT.as_secs()),
            "--disable-slash-commands".into(),
        ]);
        // A model id with its effort in it (`-low`) takes no other.
        if !["-low", "-medium", "-high"].iter().any(|e| self.options.model.ends_with(e)) {
            args.extend(["--effort".into(), self.options.effort.clone()]);
        }
        args
    }

    /// Runs agy on `prompt` with `jpeg` as `image.jpg` in a folder of its own.
    fn call(&self, prompt: impl FnOnce(&Path) -> String, jpeg: &[u8]) -> Result<(Envelope, String, u64), AiError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "c1studio-agy-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).map_err(|e| AiError::Cli(format!("agy: a folder for the photo: {e}")))?;
        let _gone = RemoveOnDrop(dir.clone());
        let image = dir.join("image.jpg");
        std::fs::write(&image, jpeg).map_err(|e| AiError::Cli(format!("agy: the photo's file: {e}")))?;
        // The prompt (instructions, vocabulary, schema, a sheet's 36 lines of context) can
        // pass what a Windows command line holds, so it goes in a file beside the photo.
        let instructions = dir.join("prompt.md");
        std::fs::write(&instructions, prompt(&image))
            .map_err(|e| AiError::Cli(format!("agy: the prompt's file: {e}")))?;
        let ask = format!("Follow the instructions in {} exactly.", instructions.display());
        let started = Instant::now();
        let mut child = command(&self.program)
            .args(self.args(&ask, &dir))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| AiError::Cli(format!("agy would not start: {e}")))?;
        let drain = |mut pipe: Box<dyn Read + Send>| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = pipe.read_to_end(&mut bytes);
                bytes
            })
        };
        let stdout = drain(Box::new(child.stdout.take().expect("piped")));
        let stderr = drain(Box::new(child.stderr.take().expect("piped")));
        let ended = loop {
            match child.try_wait() {
                Ok(Some(_)) => break Ok(()),
                Ok(None) => {}
                Err(e) => break Err(AiError::BadReply(format!("agy: {e}"))),
            }
            if self.options.stopped() {
                break Err(AiError::Stopped);
            }
            if started.elapsed() > CALL_TIMEOUT + Duration::from_secs(60) {
                break Err(AiError::BadReply(format!("no answer from agy in {} minutes", CALL_TIMEOUT.as_secs() / 60)));
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        if let Err(e) = ended {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let millis = started.elapsed().as_millis() as u64;
        let stdout = String::from_utf8_lossy(&stdout.join().unwrap_or_default()).into_owned();
        // No envelope: agy ended early (its connection dropped, it crashed), which is worth
        // another try; unless what it said is that it is not signed in or out of quota.
        let envelope = serde_json::from_str::<Envelope>(stdout.trim()).map_err(|_| {
            let stderr = stderr.join().unwrap_or_default();
            let said = String::from_utf8_lossy(&stderr);
            let last = said.lines().chain(stdout.lines()).rfind(|l| !l.trim().is_empty()).unwrap_or("").trim();
            let message = format!("agy gave no answer: {last}");
            stopping(&message).unwrap_or(AiError::Network(message))
        })?;
        Ok((envelope, stdout, millis))
    }

    fn record(&self, usage: &Usage, millis: u64, raw: String) -> RunRecord {
        RunRecord {
            provider: "gemini".into(),
            model: self.options.model.clone(),
            prompt: self.prompt,
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cache_write_tokens: 0,
            cache_read_tokens: usage.cache_read_tokens,
            cost: 0.0,
            millis,
            raw,
        }
    }

    /// Calls, trying again after a pause on what may pass (the network, a busy server, an
    /// answer that broke off), and tells `progress` how it goes.
    fn call_again(
        &self,
        prompt: &dyn Fn(&Path) -> String,
        jpeg: &[u8],
        progress: &Option<Progress>,
    ) -> Result<(Envelope, String, u64), AiError> {
        let attempts = self.options.attempts.min(ATTEMPTS);
        let mut attempt = 0;
        loop {
            attempt += 1;
            tell(progress, Step::Sent { attempt });
            match self
                .call(prompt, jpeg)
                .and_then(|(envelope, stdout, millis)| failure(&envelope).map_or(Ok((envelope, stdout, millis)), Err))
            {
                Ok(done) => return Ok(done),
                Err(e) if e.retryable() && attempt < attempts && !self.options.stopped() => {
                    tell(progress, Step::Retrying { attempt, of: attempts, why: e.to_string() });
                    std::thread::sleep(Duration::from_secs(2u64.pow(attempt)));
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn shape(&self) -> String {
        format!(
            "Reply with a single fenced json block and nothing else. The object follows this JSON Schema:\n{}",
            self.schema
        )
    }
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Words in an error that say it may pass: the service busy, the answer's stream broken
/// off. Matched as whole words, so "500" is not found in "1500 px".
const TRANSIENT: [&str; 13] = [
    "unavailable",
    "overloaded",
    "timeout",
    "interrupted",
    "stream",
    "connection",
    "reset",
    "eof",
    "deadline",
    "internal",
    "500",
    "502",
    "503",
];

fn transient(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("timed out") || lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| TRANSIENT.contains(&w))
}

/// An error no other photo would fare better with: an exhausted quota, no sign-in.
fn stopping(message: &str) -> Option<AiError> {
    let lower = message.to_lowercase();
    if lower.contains("quota") || lower.contains("rate limit") || lower.contains("resource_exhausted") {
        Some(AiError::Limit(format!("Gemini: {message}")))
    } else if lower.contains("sign in") || lower.contains("login") || lower.contains("unauthenticated") {
        Some(AiError::Cli(format!("agy is not signed in: run agy once to sign in ({message})")))
    } else {
        None
    }
}

/// What a failed envelope means: no sign-in and an exhausted quota stop a run; a busy
/// service or a broken-off answer is tried again.
fn failure(envelope: &Envelope) -> Option<AiError> {
    if envelope.status.eq_ignore_ascii_case("SUCCESS") {
        return None;
    }
    let message = match &envelope.error {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => format!("agy answered {}", envelope.status),
    };
    Some(
        stopping(&message).unwrap_or_else(|| {
            if transient(&message) { AiError::Network(message) } else { AiError::BadReply(message) }
        }),
    )
}

/// The JSON object in a reply: the whole reply, the last fenced `json` block, or the
/// first balanced `{…}` in it, whichever reads.
pub(crate) fn extract_json(text: &str) -> Option<Value> {
    let text = text.trim();
    if let Ok(value @ Value::Object(_)) = serde_json::from_str(text) {
        return Some(value);
    }
    let fenced = text.rsplit("```").enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, block)| block).find_map(|block| {
        let body = block.trim_start().strip_prefix("json").unwrap_or(block);
        serde_json::from_str::<Value>(body.trim()).ok().filter(Value::is_object)
    });
    // Else the first balanced `{…}` that reads, prose braces before it skipped. An object
    // begun (`{"`) that never closes is an answer cut off: nothing after it is the answer
    // (an object inside it is a part of it), and it is no answer.
    fenced.or_else(|| {
        for (start, _) in text.match_indices('{') {
            match balanced(&text[start..]) {
                Balanced::Read(value) => return Some(value),
                Balanced::Open if text[start + 1..].trim_start().starts_with('"') => return None,
                Balanced::Open | Balanced::Unread => {}
            }
        }
        None
    })
}

/// What `text`, starting with `{`, starts with.
enum Balanced {
    /// An object that closes and reads.
    Read(Value),
    /// Braces that close but do not read.
    Unread,
    /// Braces that never close.
    Open,
}

fn balanced(text: &str) -> Balanced {
    let mut depth = 0i32;
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return match serde_json::from_str::<Value>(&text[..=i]) {
                        Ok(value @ Value::Object(_)) => Balanced::Read(value),
                        _ => Balanced::Unread,
                    };
                }
            }
            _ => {}
        }
    }
    Balanced::Open
}

/// The answer for each numbered photo of a sheet: `photos[i]` for photo `i + 1`, `None`
/// where the reply has none (or the label is not one of them).
fn sheet_answers(value: &Value, count: usize) -> (Vec<Option<RawAnswer>>, Vec<String>) {
    let mut answers: Vec<Option<RawAnswer>> = vec![None; count];
    let mut warnings = Vec::new();
    for item in value["photos"].as_array().into_iter().flatten() {
        let label = match &item["label"] {
            Value::Number(n) => n.as_u64(),
            Value::String(s) => s.trim().trim_start_matches('#').parse().ok(),
            _ => None,
        };
        let Some(i) = label.and_then(|n| (n as usize).checked_sub(1)).filter(|&i| i < count) else {
            warnings.push(format!("an answer for a photo not on the sheet: {}", item["label"]));
            continue;
        };
        match serde_json::from_value::<RawAnswer>(item.clone()) {
            Ok(answer) => answers[i] = Some(answer),
            Err(e) => warnings.push(format!("photo {}: {e}", i + 1)),
        }
    }
    (answers, warnings)
}

impl VisionProvider for Agy {
    fn id(&self) -> &str {
        "gemini"
    }

    fn model(&self) -> &str {
        &self.options.model
    }

    fn prompt_hash(&self) -> u64 {
        self.prompt
    }

    fn sheets(&self) -> bool {
        self.sheets
    }

    fn describe(&self, photo: &PhotoRequest) -> Result<Reply, Failed> {
        let prompt = |image: &Path| {
            format!("{}\n\nRead the image at {}.\n{}\n\n{}", self.system, image.display(), photo.context, self.shape())
        };
        let (envelope, stdout, millis) = self.call_again(&prompt, &photo.jpeg, &photo.progress)?;
        let record = self.record(&envelope.usage, millis, envelope.response.clone());
        let answer = extract_json(&envelope.response)
            .and_then(|v| serde_json::from_value::<RawAnswer>(v).ok())
            .ok_or_else(|| Failed {
                error: no_json(&envelope.response),
                record: Some(Box::new(self.record(&envelope.usage, millis, stdout))),
            })?;
        let (suggestion, warnings) = validate(&answer, &self.vocabulary);
        Ok(Reply { suggestion, warnings, record })
    }

    fn describe_sheet(&self, sheet: &SheetRequest) -> Result<SheetReply, Failed> {
        let count = sheet.contexts.len();
        let lines: Vec<String> = sheet.contexts.iter().enumerate().map(|(i, c)| format!("{}: {c}", i + 1)).collect();
        let prompt = |image: &Path| {
            format!(
                "{}\n\nRead the contact sheet at {}: {count} photos, each numbered in a black box at its top left \
                 corner, row by row from the top left. Describe each photo on its own.\nWhat the catalog knows of each:\n{}\n\n\
                 Reply with a single fenced json block and nothing else: {{\"photos\": [...]}}, one object per photo, \
                 each with \"label\" (its number) and the fields of this JSON Schema:\n{}",
                self.system,
                image.display(),
                lines.join("\n"),
                self.schema
            )
        };
        let (envelope, stdout, millis) = self.call_again(&prompt, &sheet.jpeg, &sheet.progress)?;
        let record = self.record(&envelope.usage, millis, envelope.response.clone());
        let Some(value) = extract_json(&envelope.response) else {
            return Err(Failed {
                error: no_json(&envelope.response),
                record: Some(Box::new(self.record(&envelope.usage, millis, stdout))),
            });
        };
        let (answers, warnings) = sheet_answers(&value, count);
        let replies = answers.into_iter().map(|a| a.map(|a| validate(&a, &self.vocabulary))).collect();
        Ok(SheetReply { replies, warnings, record })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_answered_without_json_fails_with_its_record() {
        let agy = Agy::asking("agy".into(), Options::default(), "Compare.", &serde_json::json!({}));
        let usage = Usage { input_tokens: 3000, output_tokens: 80, cache_read_tokens: 0 };
        let prose = Envelope { status: "SUCCESS".into(), response: "The second one.".into(), error: None, usage };
        let failed = agy.asked(&prose, "all it printed".into(), 70).unwrap_err();
        let record = failed.record.expect("the call ran");
        assert!(matches!(failed.error, AiError::BadReply(_)));
        assert_eq!((record.input_tokens, record.millis, record.raw.as_str()), (3000, 70, "all it printed"));
        let good = Envelope { response: "```json\n{\"order\": [2, 1]}\n```".into(), ..prose };
        let (answer, record) = agy.asked(&good, String::new(), 70).unwrap();
        assert_eq!((answer["order"][0].as_u64(), record.provider.as_str(), record.cost), (Some(2), "gemini", 0.0));
    }

    #[test]
    fn only_the_question_about_frames_reads_an_answer_cut_off() {
        let agy = Agy::asking("agy".into(), Options::default(), "Compare.", &serde_json::json!({}));
        let reply = |text: &str| Envelope {
            status: "SUCCESS".into(),
            response: text.into(),
            error: None,
            usage: Usage { input_tokens: 3000, output_tokens: 80, cache_read_tokens: 0 },
        };
        let cut = reply(
            "```json\n{\"order\": [2, 1], \"frames\": [{\"frame\": 2, \"reason\": \"sharp\"}, {\"frame\": 1, \"rea",
        );
        // A description, a sheet or any other question cut off: no answer, as before.
        assert!(extract_json(&cut.response).is_none());
        assert!(matches!(agy.asked(&cut, String::new(), 1).unwrap_err().error, AiError::BadReply(_)));
        // The frames: as far as it went, its order whole, and said to be cut off.
        let (answer, record) = agy.asked_frames(&cut, String::new(), 1).unwrap();
        assert_eq!(answer["order"], serde_json::json!([2, 1]));
        assert_eq!(answer["note"], crate::pick::CUT_OFF);
        assert!(record.raw.starts_with("```json"));
        // Cut in its order: no order to show; no JSON at all: as before.
        let failed = agy.asked_frames(&reply("{\"order\": [2, 1"), "printed".into(), 1).unwrap_err();
        assert!(matches!(failed.error, AiError::Truncated) && failed.record.is_some());
        assert!(matches!(
            agy.asked_frames(&reply("The second."), String::new(), 1).unwrap_err().error,
            AiError::BadReply(_)
        ));
        let whole = reply("{\"order\": [1, 2], \"note\": \"x\"}");
        assert_eq!(agy.asked_frames(&whole, String::new(), 1).unwrap().0["note"], "x");
    }

    #[test]
    fn json_is_found_however_it_is_wrapped() {
        assert_eq!(extract_json(r#"{"a": 1}"#).unwrap()["a"], 1);
        let fenced = "Here it is:\n```json\n{\"a\": 2, \"b\": \"}\"}\n```\nDone.";
        assert_eq!(extract_json(fenced).unwrap()["a"], 2);
        let bare = r#"Sure. {"a": {"b": "x\"}"}, "c": 3} trailing"#;
        assert_eq!(extract_json(bare).unwrap()["c"], 3);
        assert!(extract_json("no json here").is_none());
        assert_eq!(extract_json(r#"Use {curly} braces. {"d": 4}"#).unwrap()["d"], 4);
        assert_eq!(extract_json(r#"Use { with care. {"d": 5}"#).unwrap()["d"], 5);
        // A description or a sheet cut off: no answer (asked again), never a part of it.
        assert!(extract_json(r#"{"headline": "Tram", "keywords": [{"name": "tram"}, {"na"#).is_none());
        assert!(extract_json(r#"```json\n{"photos": [{"label": 1, "headline": "A"}, {"label": 2, "head"#).is_none());
    }

    #[test]
    fn the_envelope_says_what_failed() {
        let envelope = |status: &str, error: &str| Envelope {
            status: status.into(),
            error: Some(Value::String(error.into())),
            ..Envelope::default()
        };
        assert!(failure(&envelope("SUCCESS", "")).is_none());
        assert!(matches!(failure(&envelope("ERROR", "RESOURCE_EXHAUSTED: quota")), Some(AiError::Limit(_))));
        let signed_out = failure(&envelope("ERROR", "please sign in")).unwrap();
        assert!(matches!(signed_out, AiError::Cli(_)) && signed_out.stops_run());
        assert!(failure(&envelope("ERROR", "503 UNAVAILABLE")).unwrap().retryable());
        // A sheet's answer that broke off is tried again, not failed for all its photos.
        assert!(failure(&envelope("ERROR", "The stream was interrupted")).unwrap().retryable());
        assert!(failure(&envelope("ERROR", "connection reset by peer")).unwrap().retryable());
        assert!(!failure(&envelope("ERROR", "the request was invalid")).unwrap().retryable());
        // Whole words only: a size or an id is no server error.
        assert!(!failure(&envelope("ERROR", "image over 1500 px, id ab503c")).unwrap().retryable());
        assert!(failure(&envelope("ERROR", "unexpected EOF")).unwrap().retryable());
        assert!(stopping("agy gave no answer: please sign in").is_some_and(|e| e.stops_run()));
        let reply: Envelope = serde_json::from_str(
            r#"{"conversation_id":"x","status":"SUCCESS","response":"```json\n{\"headline\":\"Tram\"}\n```\n","duration_seconds":7.6,"num_turns":1,"usage":{"input_tokens":15029,"output_tokens":111,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":15140}}"#,
        )
        .unwrap();
        assert_eq!(reply.usage.input_tokens, 15029);
        assert_eq!(extract_json(&reply.response).unwrap()["headline"], "Tram");
    }

    #[test]
    fn a_prose_answer_is_quoted_in_the_error() {
        let error = no_json("I'm sorry,\n  it is not possible to determine\nwhere this was taken.").to_string();
        assert_eq!(
            error,
            "the answer could not be read: no JSON answer; the model said: \
             \"I'm sorry, it is not possible to determine where this was taken.\""
        );
        assert_eq!(no_json("  \n").to_string(), "the answer could not be read: no JSON answer");
        let long = no_json(&"word ".repeat(200)).to_string();
        assert!(long.ends_with("…\"") && long.len() < 400, "{long}");
    }

    #[test]
    fn a_sheet_s_answers_go_back_to_their_photos_by_label() {
        let value = serde_json::json!({"photos": [
            {"label": 2, "headline": "Second"},
            {"label": "#1", "headline": "First"},
            {"label": 9, "headline": "Not there"},
            {"headline": "No label"}
        ]});
        let (answers, warnings) = sheet_answers(&value, 3);
        assert_eq!(answers[0].as_ref().unwrap().headline, "First");
        assert_eq!(answers[1].as_ref().unwrap().headline, "Second");
        assert!(answers[2].is_none(), "left out");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn only_gemini_models_are_offered() {
        let listed = "Fetching available models...\ngemini-4-argon-low\tGemini 4 Argon (Low)\nclaude-opus-5-5-low\tClaude Opus 5.5 (Low)\n";
        assert_eq!(parse_models(listed), vec![("gemini-4-argon-low".to_string(), "Gemini 4 Argon (Low)".to_string())]);
    }
}
