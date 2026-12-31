//! What was asked for in the chat, from the link to the file.
//!
//! - An order is a download of the queue, and then a file on its way like the ones of the catalog.
//!   One message of the bot says how it goes, with a button to cancel it, and goes away when the
//!   file arrives.
//! - That message changes every few seconds at most, and never while Telegram asks for some time.
//! - What is under way is written down. When ymd opens it goes on by itself: whoever asked for it
//!   may be far from the window.
//! - A video that is too large stays on the PC, and the bot offers a smaller copy of it. That one
//!   is another order.

use super::fit;
use super::words::Words;
use super::{Action, Chat};
use crate::addon::blocking;
use crate::model::{
    CommandError, EnqueueRequest, ErrorCode, Job, JobId, JobStage, MediaKind, MediaRef,
    TelegramSend, TelegramSendStage,
};
use crate::settings;
use crate::telegram::api::{Button, Failure};
use crate::telegram::sends::Sending;
use serde::{Deserialize, Serialize};
use std::future::{pending, Future};
use tokio::sync::watch;
use tokio::time::Instant;

/// How many can be under way.
const ORDERS_MAX: usize = 50;
/// How many offers of a smaller copy are kept, in case the person takes one.
const OFFERS_MAX: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    job: JobId,
    /// Of the download: what the person sees of it.
    seq: u64,
    url: String,
    preset: String,
    /// The message it was asked for in.
    asked: Option<i64>,
    /// The one that says how it goes.
    message: Option<i64>,
    step: Step,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Download,
    /// The entry of the catalog that is being sent.
    Send(i64),
    /// The file is in the chat, and the message of the order is not gone yet.
    Arrived,
    /// It did not fit, and there is a smaller copy to choose.
    Offer,
}

/// What came of a download.
enum Got {
    /// Its entry in the catalog.
    Filed(i64),
    /// Nothing: yt-dlp skipped it, and there is no file of it in that format. This preset gets it.
    Skipped(String),
}

/// How an order ends.
pub(super) enum End {
    /// The file is in the chat.
    Arrived,
    Says(String),
    /// It says it with the button of a smaller copy.
    Offers(String, Button),
}

/// The message of an order, or of what is made from a file ([`super::errands`]).
pub(super) struct Card {
    /// What its button cancels.
    id: JobId,
    /// What tells it from the others: the number of the download, or what is made.
    label: String,
    pub title: Option<String>,
    message: Option<i64>,
    shown: String,
    /// When it changed last.
    changed: Option<Instant>,
}

impl Card {
    pub fn new(id: JobId, label: String, message: Option<i64>) -> Self {
        Self {
            id,
            label,
            title: None,
            message,
            shown: String::new(),
            changed: None,
        }
    }

    pub fn text(&self, words: Words, state: &str) -> String {
        words.card(self.title.as_deref(), &self.label, state)
    }
}

impl Chat {
    /// The links of a message that are in the queue already.
    pub(super) fn asked_in(&self, message: i64) -> Vec<String> {
        let links = self.telegram.memory(|chat| {
            let orders = chat.orders.iter().filter(|o| o.asked == Some(message));
            orders.map(|order| order.url.clone()).collect()
        });
        links.unwrap_or_default()
    }

    /// Whether that link is on its way already in that format.
    pub(super) fn is_at(&self, url: &str, preset: &str) -> bool {
        let same = |o: &Order| o.url == url && o.preset == preset && o.step != Step::Offer;
        let is_at = self.telegram.memory(|chat| chat.orders.iter().any(same));
        is_at.unwrap_or_default()
    }

    /// Whether one more can be under way. Says it when it can't.
    pub(super) fn has_room(&self) -> bool {
        let under_way = self.telegram.memory(|chat| {
            let orders = chat.orders.iter();
            let orders = orders.filter(|order| order.step != Step::Offer).count();
            orders + chat.errands.len()
        });
        let room = under_way.is_some_and(|orders| orders < ORDERS_MAX);
        if !room {
            self.say(self.words().too_many(ORDERS_MAX), Vec::new());
        }
        room
    }

    /// Puts a link in the queue. Not when there are too many already.
    pub(super) async fn order(&self, url: String, preset: String, asked: Option<i64>) -> bool {
        if !self.has_room() {
            return false;
        }
        let (telegram, words) = (&self.telegram, self.words());
        let job = match telegram.env.download(request(&url, &preset)).await {
            Ok(job) => job,
            Err(e) => {
                log::warn!("telegram: a link did not get in the queue: {}", e.detail);
                self.say(words.failed(e.code), Vec::new());
                return true;
            }
        };
        let order = Order {
            job: job.id,
            seq: job.seq,
            url,
            preset,
            asked,
            message: None,
            step: Step::Download,
        };
        self.begin(order).await;
        true
    }

    /// Sends the file of that link the catalog has already in that format.
    pub(super) async fn order_made(&self, url: String, preset: String, item: i64, seq: u64) {
        if !self.has_room() {
            return;
        }
        self.begin(Order {
            // Of no download.
            job: JobId::new_v4(),
            seq,
            url,
            preset,
            asked: None,
            message: None,
            step: Step::Send(item),
        })
        .await;
    }

    async fn begin(&self, order: Order) {
        let telegram = &self.telegram;
        telegram.note(|chat| chat.orders.push(order.clone())).await;
        let me = self.clone();
        telegram.while_in_use(async move { me.see_to(order).await });
    }

    /// Goes on with what another session of ymd left half way.
    pub(super) fn go_on(&self) {
        let left = self.telegram.memory(|chat| {
            if std::mem::replace(&mut chat.seen_to, true) {
                return (Vec::new(), Vec::new());
            }
            let orders = chat.orders.iter().filter(|o| o.step != Step::Offer);
            (orders.cloned().collect(), chat.errands.clone())
        });
        let (orders, errands) = left.unwrap_or_default();
        errands.into_iter().for_each(|errand| self.set_to(errand));
        for order in orders {
            let me = self.clone();
            self.telegram.while_in_use(async move {
                if order.step == Step::Download {
                    if let Err(e) = me.telegram.env.resume(order.job).await {
                        log::warn!("telegram: a download does not go on: {}", e.detail);
                    }
                }
                me.see_to(order).await;
            });
        }
    }

    /// Stops an order, or what is made from a file. Not one that ended.
    pub(super) async fn cancel(&self, id: &JobId) -> bool {
        if self.stop_errand(id) {
            return true;
        }
        let telegram = &self.telegram;
        let step = telegram.memory(|chat| {
            let order = chat.orders.iter().find(|order| order.job == *id);
            order.map(|order| order.step)
        });
        match step.flatten() {
            Some(Step::Download) => match telegram.env.cancel(*id).await {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("telegram: a download was not canceled: {}", e.detail);
                    false
                }
            },
            Some(Step::Send(item)) => {
                let its = |run: &Sending| run.whole && run.send.item_id == item;
                let out = telegram.runs.take_out(its);
                !out.is_empty()
            }
            Some(Step::Arrived | Step::Offer) | None => false,
        }
    }

    /// Asks for the smaller copy that was offered in an order.
    pub(super) async fn order_smaller(&self, id: &JobId, height: u32) -> bool {
        if !settings::FIT_HEIGHTS.contains(&height) {
            return false;
        }
        let url = self.telegram.memory(|chat| {
            // The button is there before Telegram says so, and that answer can be lost.
            let offered = |o: &&Order| matches!(o.step, Step::Offer | Step::Send(_));
            let mut offers = chat.orders.iter().filter(offered);
            offers.find(|o| o.job == *id).map(|o| o.url.clone())
        });
        let Some(url) = url.flatten() else {
            return false;
        };
        let ordered = self.order(url, settings::fit_id(height), None).await;
        if ordered {
            self.telegram
                .memory(|chat| chat.orders.retain(|order| order.job != *id));
        }
        ordered
    }

    /// Takes an order to its end.
    async fn see_to(&self, mut order: Order) {
        let words = self.words();
        let mut card = Card::new(order.job, words.number(order.seq), order.message);
        let end = loop {
            let got = match order.step {
                Step::Arrived => break End::Arrived,
                Step::Send(item) => Ok(Got::Filed(item)),
                Step::Download | Step::Offer => self.download(&order, &mut card).await,
            };
            let state = match got {
                Ok(Got::Filed(item)) => break self.deliver(&order, item, &mut card).await,
                Ok(Got::Skipped(preset)) => match self.order_anew(&order, preset).await {
                    Ok(anew) => {
                        (card.id, card.label) = (anew.job, words.number(anew.seq));
                        order = anew;
                        continue;
                    }
                    Err(state) => state,
                },
                Err(state) => state,
            };
            break End::Says(card.text(words, &state));
        };
        if matches!(end, End::Arrived) {
            // The message can take long to go, and closing ymd meanwhile must not send it twice.
            self.now_at(&order.job, Step::Arrived).await;
        }
        let offers = matches!(end, End::Offers(..));
        self.close(&card, end).await;
        self.telegram
            .note(|chat| {
                let at = chat.orders.iter().position(|o| o.job == order.job);
                let ended = at.map(|at| chat.orders.remove(at));
                if let Some(ended) = ended.filter(|_| offers) {
                    let step = Step::Offer;
                    chat.orders.push(Order { step, ..ended });
                }
                forget_old_offers(&mut chat.orders);
            })
            .await;
    }

    /// Puts a skipped order in the queue with a preset that is not skipped. It takes the place of the
    /// other, also in its message.
    async fn order_anew(&self, order: &Order, preset: String) -> Result<Order, String> {
        let job = self
            .telegram
            .env
            .download(request(&order.url, &preset))
            .await;
        let job = job.map_err(|e| self.words().failed(e.code))?;
        let anew = |order: &Order| Order {
            job: job.id,
            seq: job.seq,
            preset: preset.clone(),
            ..order.clone()
        };
        let noted = self.telegram.note(|chat| {
            let mut orders = chat.orders.iter_mut();
            let order = orders.find(|o| o.job == order.job)?;
            *order = anew(order);
            Some(order.clone())
        });
        Ok(noted.await.flatten().unwrap_or_else(|| anew(order)))
    }

    async fn now_at(&self, id: &JobId, step: Step) {
        self.telegram
            .note(|chat| {
                let mut orders = chat.orders.iter_mut();
                if let Some(order) = orders.find(|order| order.job == *id) {
                    order.step = step;
                }
            })
            .await;
    }

    /// Follows the download, and finds what it saved. If there is nothing to send, says why.
    async fn download(&self, order: &Order, card: &mut Card) -> Result<Got, String> {
        let (telegram, words) = (&self.telegram, self.words());
        let news = telegram.downloads.follow(order.job);
        let known = || telegram.env.job(&order.job);
        let how = |card: &mut Card, job: &Job| {
            card.title.clone_from(&job.title);
            words.downloading(job)
        };
        let ended = self.tell(card, news, known, how, pending()).await;
        let saved = ended.as_ref().is_some_and(|job| job.filepath.is_some());
        let kind = match &ended {
            Some(job) if job.stage == JobStage::Canceled => return Err(words.canceled().into()),
            Some(job) if job.stage == JobStage::Error => {
                let why = job.error.as_ref().map(|e| e.code);
                return Err(words.failed(why.unwrap_or(ErrorCode::Unknown)));
            }
            Some(job) => Some(job.kind),
            // It ended, or was discarded, while nobody looked.
            None => None,
        };
        let (me, seq) = (self.clone(), order.seq);
        let filed = blocking(move || Ok(me.telegram.env.history().saved_by(seq)?)).await;
        match (filed, kind) {
            (Ok(Some(item)), _) => Ok(Got::Filed(item)),
            (Ok(None), Some(_)) if !saved && !telegram.env.settings().use_download_archive => {
                Err(words.nothing().into())
            }
            (Ok(None), Some(kind)) if !saved => {
                let earlier = self.downloaded_before(order, kind).await;
                earlier.ok_or_else(|| words.skipped().into())
            }
            (_, Some(_)) => Err(words.unfiled().into()),
            (_, None) => Err(words.lost().into()),
        }
    }

    /// With its archive, yt-dlp skips what it downloaded once: the one there is goes. If it is in
    /// another format, it has to be downloaded in this one.
    async fn downloaded_before(&self, order: &Order, kind: MediaKind) -> Option<Got> {
        let probe = self.telegram.env.probe(&order.url).await.ok()?;
        let (site, id) = (probe.site, probe.id?);
        let settings = self.telegram.env.settings();
        let preset = order.preset.clone();
        let anew = settings::anew_id(&settings, &preset);
        let me = self.clone();
        let found = blocking(move || {
            let history = me.telegram.env.history();
            let owned = history.owned(&[MediaRef { site, id }])?;
            let Some(any) = owned.first() else {
                return Ok(None);
            };
            let other = anew.as_deref().unwrap_or(&preset);
            if let Some((same, _)) = history.made_as(any.item.id, [&preset, other])? {
                return Ok(Some(Got::Filed(same)));
            }
            let last = owned.iter().find(|o| o.item.kind == kind);
            let last = last.map(|o| Got::Filed(o.item.id));
            Ok(anew.map(Got::Skipped).or(last))
        });
        found.await.ok().flatten()
    }

    /// Sends the file and follows it.
    async fn deliver(&self, order: &Order, item: i64, card: &mut Card) -> End {
        let (telegram, words) = (&self.telegram, self.words());
        self.now_at(&order.job, Step::Send(item)).await;
        let run = JobId::new_v4();
        let mut news = telegram.files.follow(run);
        let usual = settings::usual_id(&telegram.env.settings(), &order.preset);
        let send = match telegram.dispatch(item, run, true, usual).await {
            Ok(send) => send,
            Err(e) => return self.stays(card, e.code),
        };
        // Somebody sent it from the catalog before.
        if send.run_id != run {
            news = telegram.files.follow(send.run_id);
        }
        let known = || telegram.sending(&send.run_id);
        let how = |card: &mut Card, send: &TelegramSend| {
            card.title.get_or_insert_with(|| send.title.clone());
            words.sending(send)
        };
        let Some(ended) = self.tell(card, news, known, how, pending()).await else {
            // The one of the catalog, that got there first.
            return End::Arrived;
        };
        match (ended.stage, ended.error) {
            (TelegramSendStage::Done, _) => End::Arrived,
            // It could go whole until Telegram stopped taking the data of the app.
            (TelegramSendStage::Error, Some(e))
                if matches!(e.code, ErrorCode::TelegramTooLarge | ErrorCode::TelegramApi) =>
            {
                self.offer(order, item, card).await
            }
            (TelegramSendStage::Error, Some(e)) => self.stays(card, e.code),
            _ => End::Says(card.text(words, words.not_sent())),
        }
    }

    /// It could not be sent.
    pub(super) fn stays(&self, card: &Card, why: ErrorCode) -> End {
        let words = self.words();
        let state = match why {
            ErrorCode::FileChanged => words.failed(why),
            _ => words.stays(why),
        };
        End::Says(card.text(words, &state))
    }

    /// Looks for a copy of the video that a bot can send.
    async fn offer(&self, order: &Order, item: i64, card: &Card) -> End {
        let (telegram, words) = (&self.telegram, self.words());
        let me = self.clone();
        let size = blocking(move || {
            let recording = me.telegram.env.history().recording(item)?;
            let file = recording.map(|r| std::fs::metadata(r.filepath));
            file.transpose().map_err(CommandError::unknown)
        });
        let Ok(Some(file)) = size.await else {
            return self.stays(card, ErrorCode::FileChanged);
        };
        let settings = telegram.env.settings();
        let preset = settings::preset(&settings, &order.preset);
        let most = preset.and_then(|preset| preset.video.max_height);
        let limit = telegram.limits().file;
        let copy = match telegram.env.probe(&order.url).await {
            // This one is as tall as its preset lets it, or as there is.
            Ok(probe) => {
                let below = most.into_iter().chain(probe.max_height).min();
                fit::best(&probe, below, limit)
            }
            Err(e) => {
                log::warn!("telegram: no smaller copy: {}", e.detail);
                None
            }
        };
        let text = words.too_large(file.len(), limit, order.seq);
        let text = words.under(card.title.as_deref(), &text);
        let button = copy.and_then(|(height, size)| {
            let text = words.smaller(height, size);
            Action::Smaller(order.job, height).button(text)
        });
        match button {
            Some(button) => End::Offers(text, button),
            None => End::Says(text),
        }
    }

    /// Keeps the message of an order up to date until what it tells of ends, and returns how. `how`
    /// says it in words, and nothing when it ended. Nothing either if there is no news of it, or
    /// nobody waits for it any more. That is `gone`, and dropping this instead can lose the number of
    /// its message.
    pub(super) async fn tell<T: Clone>(
        &self,
        card: &mut Card,
        mut news: watch::Receiver<Option<T>>,
        known: impl Fn() -> Option<T>,
        how: impl Fn(&mut Card, &T) -> Option<String>,
        gone: impl Future<Output = ()>,
    ) -> Option<T> {
        tokio::pin!(gone);
        loop {
            // It can have changed before anybody followed it.
            let told = news.borrow_and_update().clone();
            let now = told.or_else(&known)?;
            let Some(state) = how(card, &now) else {
                return Some(now);
            };
            let later = self.show(card, &state).await;
            tokio::select! {
                () = &mut gone => return None,
                heard = news.changed() => heard.ok()?,
                () = tokio::time::sleep_until(later.unwrap_or_else(Instant::now)),
                    if later.is_some() => {}
            }
        }
    }

    /// Says how an order goes. When it is too soon for that, returns the time it has to wait for.
    async fn show(&self, card: &mut Card, state: &str) -> Option<Instant> {
        let text = card.text(self.words(), state);
        if text == card.shown {
            return None;
        }
        let edit = self.telegram.pace.edit;
        let soon = card.changed.map(|at| at + edit).max(self.quiet_until());
        if soon.is_some_and(|until| until > Instant::now()) {
            return soon;
        }
        let buttons = Action::Cancel(card.id).button(self.words().cancel().into());
        let buttons = buttons.as_slice();
        let Some(message) = card.message else {
            card.message = self.write(&text, buttons).await;
            card.changed = Some(Instant::now());
            card.shown = text;
            let (id, message) = (card.id, card.message);
            self.telegram
                .note(|chat| {
                    let orders = chat.orders.iter_mut().map(|o| (o.job, &mut o.message));
                    let errands = chat.errands.iter_mut().map(|e| (e.id, &mut e.message));
                    if let Some((_, its)) = orders.chain(errands).find(|(its, _)| *its == id) {
                        *its = message;
                    }
                })
                .await;
            return None;
        };
        let api = self.telegram.api().ok()?;
        card.changed = Some(Instant::now());
        match api
            .rewrite(&self.key, self.id, message, &text, buttons)
            .await
        {
            Err(Failure::Wait(asked)) => {
                self.be_quiet(asked);
                self.quiet_until()
            }
            // The next one will say more.
            Err(Failure::Unreachable { .. }) => Some(Instant::now() + edit),
            // It says that already, or the person deleted it.
            Ok(()) | Err(_) => {
                card.shown = text;
                None
            }
        }
    }

    /// The last thing the message of an order says.
    pub(super) async fn close(&self, card: &Card, end: End) {
        let (key, id) = (&self.key, self.id);
        let (text, button) = match end {
            End::Arrived => {
                let Some(message) = card.message else { return };
                if self
                    .insist(|api| api.erase(key, id, message))
                    .await
                    .is_some()
                {
                    return;
                }
                let words = self.words();
                (card.text(words, words.sent()), None)
            }
            End::Says(text) => (text, None),
            End::Offers(text, button) => (text, Some(button)),
        };
        let buttons = button.as_slice();
        match card.message {
            Some(message) => {
                self.insist(|api| api.rewrite(key, id, message, &text, buttons))
                    .await;
            }
            None => {
                self.write(&text, buttons).await;
            }
        }
    }
}

fn request(url: &str, preset: &str) -> EnqueueRequest {
    EnqueueRequest {
        url: url.into(),
        preset_id: preset.into(),
        playlist_items: None,
        output_dir: None,
        video_password: None,
        twofactor: None,
        title: None,
        thumbnail: None,
        clip: None,
        album: None,
    }
}

fn forget_old_offers(orders: &mut Vec<Order>) {
    let offers = orders.iter().filter(|o| o.step == Step::Offer).count();
    let mut old = offers.saturating_sub(OFFERS_MAX);
    orders.retain(|order| {
        let goes = order.step == Step::Offer && old > 0;
        old -= usize::from(goes);
        !goes
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(step: Step) -> Order {
        Order {
            job: JobId::new_v4(),
            seq: 1,
            url: "https://example.com/a".into(),
            preset: "m4a".into(),
            asked: Some(3),
            message: Some(7),
            step,
        }
    }

    #[test]
    fn only_the_last_offers_are_kept() {
        let mut orders = vec![order(Step::Offer), order(Step::Download)];
        orders.extend((0..OFFERS_MAX).map(|_| order(Step::Offer)));
        let jobs: Vec<_> = orders.iter().map(|o| o.job).collect();
        forget_old_offers(&mut orders);
        let left: Vec<_> = orders.iter().map(|o| o.job).collect();
        assert_eq!(left, jobs[1..]);
    }

    #[test]
    fn it_is_written_down_and_read_again() {
        for step in [Step::Download, Step::Send(7), Step::Arrived, Step::Offer] {
            let order = order(step);
            let json = serde_json::to_string(&order).unwrap();
            let again: Order = serde_json::from_str(&json).unwrap();
            assert_eq!((again.job, again.step), (order.job, step), "{json}");
        }
    }
}
