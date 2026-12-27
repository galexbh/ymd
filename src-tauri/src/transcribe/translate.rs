//! Translation on this computer: runs `ymd-translate` with a file of sentences and reads them in
//! another language. Its `PROTOCOL.md` describes the conversation.
//!
//! - The sentences go in a file, never in the arguments, which any program can read.
//! - What comes back is not trusted: it has to be the sentences asked for, in order, and one that
//!   can't be a translation is left as it was.

use super::cues;
use super::sentences::{makes_sense, Sentence};
use crate::addon::program::{self, Failure, Limits, Lines, Silence, PROTOCOL};
use crate::addon::Stop;
use crate::deps::translator::{self, Engine};
use crate::model::{CommandError, ErrorCode};
use serde::Deserialize;
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncRead;

const NAME: &str = "the translator";

pub struct Request<'a> {
    pub engine: &'a Engine,
    pub sentences: Arc<Vec<Sentence>>,
    /// The language they are in; without it, the text tells.
    pub from: Option<&'a str>,
    pub to: &'a str,
    /// Folder of this run, already there.
    pub dir: &'a Path,
    pub limits: Limits,
}

#[derive(Debug)]
pub struct Translated {
    pub from: String,
    /// One for each sentence.
    pub texts: Vec<String>,
}

/// Why there is no translation.
#[derive(Debug)]
pub enum Miss {
    /// The models in `pairs` are not there: none of them, if the language is not known.
    Models {
        from: Option<String>,
        pairs: Vec<String>,
    },
    /// It is in that language already.
    Same,
    Stopped(Stop),
}

impl From<CommandError> for Miss {
    fn from(error: CommandError) -> Self {
        Self::Stopped(error.into())
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Ready {
        protocol: u32,
        from: String,
    },
    Sentence {
        id: usize,
        text: String,
    },
    Progress {
        done: usize,
        total: usize,
    },
    Done,
    Error {
        kind: String,
        #[serde(default)]
        detail: String,
        #[serde(default)]
        from: String,
        #[serde(default)]
        pairs: Vec<String>,
    },
    /// Something a later version adds.
    #[serde(other)]
    Other,
}

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

/// Translates `req.sentences`. `progress` gets how much is done, from 0 to 1. `cancel` ends when
/// they are no longer wanted.
pub async fn translate(
    req: &Request<'_>,
    mut progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<Translated, Miss> {
    let (file, sentences) = (req.dir.join("sentences.jsonl"), Arc::clone(&req.sentences));
    let text = crate::addon::blocking(move || write(&sentences, file)).await?;
    let mut command = crate::process::command(&req.engine.exe);
    command
        .args(["--protocol", "1", "--to", req.to, "--text"])
        .arg(&text)
        .arg("--models")
        .arg(&req.engine.models);
    if let Some(from) = req.from {
        command.args(["--from", from]);
    }
    let mut miss = None;
    let translated = program::run(
        NAME,
        &mut command,
        |out| listen(out, req, &mut miss, &mut progress),
        cancel,
    );
    translated.await.map_err(|failure| match failure {
        Failure::Stopped(stop) => Miss::Stopped(stop),
        Failure::Broken(why) | Failure::Failed(why) => {
            miss.unwrap_or_else(|| CommandError::new(ErrorCode::TranslateFailed, why).into())
        }
    })
}

/// Writes the sentences as the program takes them.
fn write(sentences: &[Sentence], path: PathBuf) -> Result<PathBuf, CommandError> {
    let unwritten =
        |e: std::io::Error| CommandError::new(ErrorCode::TranslateFailed, e.to_string());
    let file = std::fs::File::create(&path).map_err(unwritten)?;
    let mut out = std::io::BufWriter::new(file);
    for (id, sentence) in sentences.iter().enumerate() {
        let line = serde_json::json!({ "id": id, "text": sentence.text });
        writeln!(out, "{line}").map_err(unwritten)?;
    }
    out.flush().map_err(unwritten)?;
    Ok(path)
}

/// Reads the program until it says how it ended. `miss` gets why it can't, when ymd can do
/// something about it.
async fn listen(
    out: impl AsyncRead + Unpin,
    req: &Request<'_>,
    miss: &mut Option<Miss>,
    progress: &mut impl FnMut(f64),
) -> Result<Option<Translated>, Failure> {
    let mut lines = Lines::new(out, req.limits.ready);
    let mut language = None;
    let mut texts: Vec<String> = Vec::with_capacity(req.sentences.len());
    loop {
        let event = match lines.next().await {
            Ok(event) => event,
            Err(Silence::Over) => return Ok(None),
            Err(Silence::TooLong) => {
                return Err(Failure::Broken(format!("{NAME} stopped answering")))
            }
            Err(Silence::Senseless(why)) => return Err(failed(&why)),
        };
        match event {
            Event::Ready { protocol, .. } if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Event::Ready { .. } if language.is_some() => return Err(failed("started twice")),
            Event::Ready { from, .. } => {
                language = Some(known(from)?);
                lines.wait_again(req.limits.quiet);
            }
            Event::Sentence { id, text } => {
                let source = req.sentences.get(id).filter(|_| id == texts.len());
                let Some(source) = source.filter(|_| language.is_some()) else {
                    return Err(failed("sent a sentence nobody asked for"));
                };
                let text = cues::clean(&text).replace('\n', " ");
                let good = makes_sense(&source.text, &text);
                texts.push(if good { text } else { source.text.clone() });
                lines.wait_again(req.limits.quiet);
            }
            Event::Progress { done, total } => {
                progress((done as f64 / total.max(1) as f64).min(1.0));
            }
            Event::Done => {
                return match language {
                    Some(from) if texts.len() == req.sentences.len() => {
                        Ok(Some(Translated { from, texts }))
                    }
                    _ => Err(failed("ended before the text did")),
                };
            }
            Event::Error {
                kind,
                detail,
                from,
                pairs,
            } => {
                match kind.as_str() {
                    "missing" => {
                        let from = known(from)?;
                        // Those of this translation, whatever else it says: ymd downloads them.
                        let mut route = translator::route(&from, req.to);
                        route.retain(|pair| pairs.contains(pair));
                        if !route.is_empty() {
                            *miss = Some(Miss::Models {
                                from: Some(from),
                                pairs: route,
                            });
                        }
                    }
                    "same" => *miss = Some(Miss::Same),
                    _ => {}
                }
                let said = program::detail(&format!("{kind}: {detail}"));
                return Err(failed(&format!("said {said}")));
            }
            Event::Other => {}
        }
    }
}

/// A language it says: it ends up in the name of a file.
fn known(code: String) -> Result<String, Failure> {
    if translator::knows(&code) {
        Ok(code)
    } else {
        Err(failed("said a language that is not one"))
    }
}
