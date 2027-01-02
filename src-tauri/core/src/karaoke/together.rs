//! A song that somebody sings here for others, and one that somebody else sings and is heard here.
//! Who the others are, and how it gets to them, is not known here ([`crate::rooms`]).

use super::share::Beat;
use super::stage::{Copy, Goes, OpenedHeard, Out, Singer};
use super::{hear, is_device, library, talk, Karaoke, Playing};
use crate::addon::program::Failure;
use crate::karaoke::melody::Melody;
use crate::karaoke::score::Score;
use crate::model::{CmdResult, JobId, LyricLine, LyricsMarks, SingDifficulty, SingState};
use std::sync::Arc;

/// What is sung is of everybody: the lines and the melody are the same for all, already in the places
/// of the own copy.
pub struct Together {
    pub copy: Copy,
    pub lines: Vec<LyricLine>,
    pub marks: LyricsMarks,
    pub melody: Melody,
    pub difficulty: SingDifficulty,
    /// From 0 to 1.
    pub music: f64,
    pub voice: f64,
    /// Nothing for the one that the system uses.
    pub microphone: Option<String>,
    /// How late a voice comes, in milliseconds.
    pub delay: i32,
    /// Whether the noise that never stops is taken out of what the microphone hears.
    pub clean: bool,
    /// The run of this same song that was closed after a long pause, or in [`Karaoke::rest`]: it goes on
    /// from where it was.
    pub after: Option<JobId>,
    pub out: Out,
}

impl Karaoke {
    /// Opens a song, in pause, to sing it for others, and closes what there was. It is no mark of
    /// the song: its lyrics can be others.
    pub async fn sing_together(self: &Arc<Self>, song: Together) -> CmdResult<SingState> {
        let Together {
            copy,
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
            out,
        } = song;
        is_device(microphone.as_deref())?;
        let exe = self.program().await?;
        let usual = self.stage.usual(microphone.as_deref(), clean);
        let score = Score::new(
            &melody.asked(&lines, marks),
            melody.moments,
            difficulty,
            usual,
        );
        let delay = delay.clamp(*talk::DELAYS.start(), *talk::DELAYS.end());
        // The name is only for the mark.
        let singer = Singer::new(String::new(), difficulty, score, delay, clean, lines);
        self.play(Playing {
            exe,
            item_id: copy.item_id,
            folder: copy.folder,
            total: copy.ms,
            singer: Some(singer),
            after,
            music,
            voice,
            microphone,
            delay,
            key: None,
            out: Some(out),
        })
    }

    /// Whether what was sung for others with this run waits where it was.
    pub fn waits(&self, run_id: &JobId, folder: &JobId) -> bool {
        self.stage.waits(run_id, folder)
    }

    /// Opens what somebody else begins to sing. Nothing if there is something of this computer: a
    /// song or a microphone that is being tried.
    pub fn hear_other(self: &Arc<Self>, copy: Copy) -> Option<JobId> {
        let OpenedHeard {
            run_id,
            gone,
            asked,
            music,
            voice,
        } = self.stage.open_heard(copy)?;
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let _turn = tokio::select! {
                biased;
                () = gone.clone().wait() => return,
                turn = me.playing.acquire() => turn,
            };
            // In a task of its own, so that a panic ends it like any other failure.
            let its = Arc::clone(&me);
            let heard = tokio::spawn(async move {
                let exe = its.program().await.map_err(|e| Failure::Stopped(e.into()));
                let request = match exe {
                    Ok(exe) => hear::Request {
                        exe,
                        song: library::folder(&its.env.songs_dir(), &copy.folder),
                        later: copy.later,
                        music,
                        voice,
                        limits: its.patience.sing,
                        #[cfg(feature = "test-support")]
                        pretend: its.env.pretend_to_hear(),
                    },
                    Err(failure) => return its.stage.finish_heard(&run_id, Err(failure)),
                };
                let tell = |news| its.stage.tell_heard(&run_id, news);
                let ended = hear::run(&request, asked, tell, gone).await;
                its.stage.finish_heard(&run_id, ended);
            });
            if let Err(e) = heard.await {
                let failed = Err(Failure::Failed(e.to_string()));
                me.stage.finish_heard(&run_id, failed);
            }
        });
        Some(run_id)
    }

    /// Gives what is being heard with this run what came of who sings.
    pub fn other_sings(&self, run_id: &JobId, beat: Beat) -> Goes {
        self.stage.heard(run_id, beat)
    }

    /// Whether the person closed it, and not somebody else or itself.
    pub fn closed_other(&self, run_id: &JobId) -> bool {
        self.stage.closed_heard(run_id)
    }

    /// Nothing more comes of who sings: once all of it is heard, it is over.
    pub fn other_ended(&self, run_id: &JobId) {
        self.stage.heard_all(run_id);
    }

    /// Nothing that is sung for others goes on, here or somewhere else.
    pub fn hush(&self) {
        self.stage.hush();
    }

    /// The same, but what is sung here waits where it is.
    pub fn rest(&self) {
        self.stage.rest();
    }
}
