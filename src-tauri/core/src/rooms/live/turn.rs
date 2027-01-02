//! A turn: whoever has it sings their own copy with what everybody has of the song, and the others
//! hear them with theirs.

use super::{Inner, Live, RunId};
use crate::karaoke::share::Beat;
use crate::karaoke::stage::{self, Copy, Goes, Out, Shared};
use crate::karaoke::together::Together;
use crate::model::{CmdResult, RoomSingRequest, SingOrder, SingState};
use crate::rooms::beat::Go;
use crate::rooms::copies::Own;
use crate::rooms::room::Ended;
use crate::rooms::say::Points;
use crate::rooms::wrong;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// How often what somebody else sings can be opened again: each time, a program starts.
const OPENS_EVERY: Duration = Duration::from_secs(1);

/// How what was sung here for others ended.
pub type Finished = (Go, Ended);

/// Something that is sung for others, and what it is in the stage of this computer.
#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    go: Go,
    run_id: RunId,
}

fn copy(own: Own) -> Copy {
    Copy {
        item_id: own.item_id,
        folder: own.folder,
        ms: own.ms,
        later: own.later,
    }
}

fn ended(how: stage::Ended) -> Ended {
    match how {
        stage::Ended::Sung(score) => {
            // Without a microphone there are none.
            let points = score.map_or((0, 0, None), |s| (s.points, s.hits, s.best));
            let (points, hits, best) = points;
            Ended::Sung(Points { points, hits, best })
        }
        stage::Ended::Left => Ended::Left,
        stage::Ended::Cut => Ended::Failed,
    }
}

impl Live {
    /// Whoever is here begins their turn, or goes on with it: the program closes after a long pause and
    /// when the connection is lost, and the turn is still theirs. It is opened in pause, as any song.
    pub async fn sing(self: &Arc<Self>, request: RoomSingRequest) -> CmdResult<SingState> {
        let RoomSingRequest {
            music,
            voice,
            microphone,
            delay,
            clean,
        } = request;
        let (go, after, own, sheet, difficulty) = self.change(|inner| {
            let own = inner.own();
            let sheet = inner.state.song().and_then(|(.., sheet)| sheet.cloned());
            let (own, sheet) = own
                .zip(sheet)
                .ok_or_else(|| wrong("the song is not here"))?;
            let waits = |sung: &Run| {
                inner.state.is_now(sung.go) && self.karaoke.waits(&sung.run_id, &own.folder)
            };
            let (go, after, to_do) = match inner.sung.filter(waits) {
                Some(Run { go, run_id }) => (go, Some(run_id), inner.state.resume(go)?),
                None => {
                    let (go, to_do) = inner.state.begin()?;
                    (go, None, to_do)
                }
            };
            let difficulty = inner.state.room().difficulty;
            Ok(((go, after, own, sheet, difficulty), to_do))
        })?;
        let moved = tokio::task::spawn_blocking(move || {
            let (lines, melody) = sheet.moved(own.later, own.ms);
            (lines, melody, sheet.marks, sheet.ms)
        });
        let opened = async {
            let moved = moved.await;
            let (lines, melody, marks, total) = moved.map_err(|_| wrong("it cannot be read"))?;
            let (queue, finished) = (Arc::clone(&self.queue), self.finished.clone());
            let tell = move |shared| match shared {
                Shared::Beat(beat) => queue.sing(go, beat),
                Shared::Ended(how) => {
                    // Nobody waits for it once the room is over.
                    let _ = finished.send((go, ended(how)));
                }
            };
            let song = Together {
                copy: copy(own),
                lines,
                marks,
                melody,
                difficulty,
                music,
                voice,
                microphone,
                delay,
                clean,
                after,
                out: Out {
                    tell: Box::new(tell),
                    voice: self.voice.subscribe(),
                    later: own.later,
                    total,
                },
            };
            self.karaoke.sing_together(song).await
        };
        let state = match opened.await {
            Ok(state) => state,
            Err(e) => {
                // What waits where it was still does.
                if !after.is_some_and(|run_id| self.karaoke.waits(&run_id, &own.folder)) {
                    self.finishes((go, Ended::Failed));
                }
                return Err(e);
            }
        };
        let run_id = state.run_id;
        // The connection can be lost while it is opened, and even be back.
        let goes_on = self.change(|inner| {
            inner.sung = Some(Run { go, run_id });
            Ok(((), inner.state.resume(go)?))
        });
        if let Err(e) = goes_on {
            if self.lock().state.is_now(go) {
                self.karaoke.rest();
            } else {
                // It is only an order for a song that was just opened.
                let _ = self.karaoke.order(&run_id, SingOrder::Stop);
            }
            return Err(e);
        }
        Ok(state)
    }

    pub(super) fn finishes(self: &Arc<Self>, (go, how): Finished) {
        self.happens(|state| state.ends(go, how));
    }

    /// Somebody else sings this. Without the same song here it is not heard, nor if whoever is here
    /// closed it before.
    pub(super) fn hears(&self, inner: &mut Inner, go: Go, beat: Beat) {
        let Some(own) = inner.own() else {
            return;
        };
        if let Some(heard) = inner.heard {
            if self.karaoke.closed_other(&heard.run_id) {
                return inner.state.closes_ears(go);
            }
            let same = heard.go == go;
            if same && self.karaoke.other_sings(&heard.run_id, beat.clone()) != Goes::Aside {
                return;
            }
        }
        let early = |opened: Instant| opened.elapsed() < OPENS_EVERY;
        if beat.over || inner.opened.is_some_and(early) {
            return;
        }
        inner.heard = self.karaoke.hear_other(copy(own)).map(|run_id| {
            // It was opened right now.
            let _ = self.karaoke.other_sings(&run_id, beat);
            Run { go, run_id }
        });
        if inner.heard.is_some() {
            inner.opened = Some(Instant::now());
        }
    }

    /// Nothing of what is heard goes on. If it was closed here, it stays so if they start again.
    pub(super) fn stops_hearing(&self, inner: &mut Inner) {
        if let Some(heard) = inner.heard.take() {
            if self.karaoke.closed_other(&heard.run_id) {
                inner.state.closes_ears(heard.go);
            }
        }
    }

    /// Whoever sang got to the end: what is left of it is heard.
    pub(super) fn hears_end(&self, inner: &mut Inner, go: Go) {
        if let Some(heard) = inner.heard.take_if(|heard| heard.go == go) {
            self.karaoke.other_ended(&heard.run_id);
        }
    }
}
