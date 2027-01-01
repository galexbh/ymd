//! Local structured logs: JSON lines in `<data dir>/logs/ymd.YYYY-MM-DD.jsonl` (UTC day,
//! rotated daily). Nothing is ever sent over the network.
//!
//! Every formatted record passes through [`redact`] before it reaches the file, and the
//! existing `log::*` calls are bridged into `tracing`. ymd's own events are kept from `info`
//! up; other crates only from `warn`.

use super::redact::redact;
use std::io::{self, Write};
use std::path::Path;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::Layer;

pub const LOG_PREFIX: &str = "ymd";
pub const LOG_SUFFIX: &str = "jsonl";

/// Keeps the background writer alive (dropping it flushes and stops it). Managed state.
///
/// Tauri ends the process without dropping managed state, so the app calls [`LogGuard::flush`]
/// on `RunEvent::Exit`; otherwise the last records ("ymd exiting", the jobs killed on quit)
/// could still be queued for the writer thread and get lost.
pub struct LogGuard(std::sync::Mutex<Option<tracing_appender::non_blocking::WorkerGuard>>);

impl LogGuard {
    pub fn new(guard: tracing_appender::non_blocking::WorkerGuard) -> Self {
        Self(std::sync::Mutex::new(Some(guard)))
    }

    /// Writes out everything queued and stops the writer (later records are dropped).
    pub fn flush(&self) {
        let guard = self.0.lock().unwrap_or_else(|p| p.into_inner()).take();
        drop(guard);
    }
}

/// Writer that buffers one formatted record and writes it redacted when dropped / flushed.
pub struct RedactingWriter<W: Write> {
    inner: W,
    buf: Vec<u8>,
}

impl<W: Write> RedactingWriter<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner,
            buf: Vec::new(),
        }
    }

    fn drain(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&self.buf).into_owned();
        self.buf.clear();
        self.inner.write_all(redact(&text).as_bytes())
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.drain()?;
        self.inner.flush()
    }
}

impl<W: Write> Drop for RedactingWriter<W> {
    fn drop(&mut self) {
        let _ = self.drain();
    }
}

/// `MakeWriter` wrapper producing [`RedactingWriter`]s.
pub struct RedactingMakeWriter<M>(pub M);

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for RedactingMakeWriter<M> {
    type Writer = RedactingWriter<M::Writer>;
    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter::new(self.0.make_writer())
    }
}

/// Daily-rotated appender writing `ymd.YYYY-MM-DD.jsonl` in `dir` (created if missing).
pub fn appender(dir: &Path) -> anyhow::Result<RollingFileAppender> {
    std::fs::create_dir_all(dir)?;
    Ok(RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_PREFIX)
        .filename_suffix(LOG_SUFFIX)
        .build(dir)?)
}

fn targets() -> Targets {
    Targets::new()
        .with_default(LevelFilter::WARN)
        // `ymd_core`, `ymd_lib` and `ymd`: a target is the beginning of the name.
        .with_target("ymd", LevelFilter::INFO)
}

/// The JSON layer every mode shares; `writer` receives already-redacted records.
pub fn json_layer<S, W>(writer: W) -> impl Layer<S> + Send + Sync + 'static
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    tracing_subscriber::fmt::layer()
        .json()
        .with_current_span(true)
        .with_span_list(false)
        .with_target(true)
        .with_writer(RedactingMakeWriter(writer))
        .with_filter(targets())
}

fn install<L>(layer: L) -> bool
where
    L: Layer<tracing_subscriber::Registry> + Send + Sync + 'static,
{
    let subscriber = tracing_subscriber::registry().with(layer);
    if tracing::subscriber::set_global_default(subscriber).is_err() {
        return false;
    }
    let _ = tracing_log::LogTracer::init_with_filter(log::LevelFilter::Info);
    true
}

/// The app: logs go through a background writer whose guard must stay alive.
pub fn init_app(dir: &Path) -> Option<LogGuard> {
    let file = match appender(dir) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("ymd: logging disabled: {e:#}");
            return None;
        }
    };
    let (writer, guard) = tracing_appender::non_blocking(file);
    install(json_layer(writer)).then(|| LogGuard::new(guard))
}

/// The cookie-bridge host: file only and synchronous (the process exits right after
/// replying). stdout is the native-messaging channel and is never written here.
pub fn init_file_only(dir: &Path) -> bool {
    match appender(dir) {
        Ok(file) => install(json_layer(file)),
        Err(_) => false,
    }
}

/// What is written down while `act` runs, for the tests.
#[cfg(test)]
pub(crate) fn written_by(act: impl FnOnce()) -> String {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let file = std::sync::Arc::new(std::fs::File::create(&log).unwrap());
    let subscriber = tracing_subscriber::registry().with(json_layer(file));
    // With a single subscriber, the first thread that comes by a line decides whether somebody hears
    // it, and another test has none. With two, all of them are asked.
    let _other = tracing::Dispatch::new(tracing_subscriber::registry());
    tracing::subscriber::with_default(subscriber, act);
    std::fs::read_to_string(log).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl<'a> MakeWriter<'a> for Sink {
        type Writer = Sink;
        fn make_writer(&'a self) -> Sink {
            self.clone()
        }
    }

    /// The two crates of ymd and its executable. A name that changed would leave the logs empty.
    #[test]
    fn everything_of_ymd_is_recorded() {
        let sink = Sink::default();
        let subscriber = tracing_subscriber::registry().with(json_layer(sink.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("of the core");
            tracing::info!(target: "ymd_lib::tray", "of the window");
            tracing::info!(target: "ymd", "of the executable --video-password hunter2");
        });
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        for who in ["of the core", "of the window", "of the executable"] {
            assert!(out.contains(who), "{who}: {out}");
        }
        assert!(!out.contains("hunter2"), "{out}");
        assert!(module_path!().starts_with("ymd_core::"));
    }

    /// What the other tests do at the same time does not silence this one.
    #[test]
    fn a_line_is_heard_even_if_another_thread_came_first() {
        let say = || tracing::info!("the same line");
        let log = written_by(|| {
            std::thread::spawn(say).join().unwrap();
            say();
        });
        assert_eq!(log.lines().count(), 1, "{log}");
    }

    #[test]
    fn records_are_json_and_redacted() {
        let sink = Sink::default();
        let subscriber = tracing_subscriber::registry().with(json_layer(sink.clone()));
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("job", id = "3f2a8d5e-1b2c-4d3e-8f9a-0b1c2d3e4f5a");
            let _e = span.enter();
            tracing::info!(
                detail = "https://x.com/v?token=abc --video-password hunter2",
                "stage finished"
            );
            tracing::debug!("not kept");
            tracing::info!(target: "hyper", "other crates only from warn");
            tracing::debug!(target: "ymd_lib::tray", "not kept");
        });
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 1, "{out}");
        let v: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(v["fields"]["message"], "stage finished");
        assert_eq!(
            v["fields"]["detail"],
            "https://[redacted] --video-password [redacted]"
        );
        assert_eq!(v["span"]["name"], "job");
        assert_eq!(v["span"]["id"], "3f2a8d5e-1b2c-4d3e-8f9a-0b1c2d3e4f5a");
        assert!(!out.contains("hunter2") && !out.contains("abc"));
    }

    /// A writer slow enough that records pile up in the non-blocking queue.
    #[derive(Clone, Default)]
    struct SlowSink(Arc<Mutex<Vec<u8>>>);
    impl Write for SlowSink {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn flushing_the_guard_writes_every_queued_record() {
        let sink = SlowSink::default();
        let (mut writer, guard) = tracing_appender::non_blocking(sink.clone());
        let guard = LogGuard::new(guard);
        // Dropping a WorkerGuard waits at most ~1 s for the queue: keep the backlog (~40 ms of
        // slow writes) far below that, so a busy CI runner can't turn it into a timing flake.
        for i in 0..20 {
            writer.write_all(format!("line {i}\n").as_bytes()).unwrap();
        }
        guard.flush();
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        assert_eq!(out.lines().count(), 20, "{out}");
        guard.flush(); // a second exit event is harmless
    }

    #[test]
    fn appender_names_files_by_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = appender(&dir.path().join("logs")).unwrap();
        file.write_all(b"{}\n").unwrap();
        file.flush().unwrap();
        let names: Vec<String> = std::fs::read_dir(dir.path().join("logs"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 1);
        let re = regex::Regex::new(r"^ymd\.\d{4}-\d{2}-\d{2}\.jsonl$").unwrap();
        assert!(re.is_match(&names[0]), "{names:?}");
    }

    #[test]
    fn writer_flush_redacts_buffered_text() {
        let sink = Sink::default();
        {
            let mut w = RedactingWriter::new(sink.clone());
            w.write_all(b"Cookie: SID=1\n").unwrap();
            w.flush().unwrap();
            w.write_all(b"second C:\\Users\\ana\\x\n").unwrap();
        }
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        assert_eq!(out, "Cookie: [redacted]\nsecond ~\\x\n");
    }
}
