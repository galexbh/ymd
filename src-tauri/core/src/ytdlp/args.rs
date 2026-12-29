//! Pure argv builder. Never goes through a shell. Snapshot-tested per preset. Owner: B.
//!
//! Behaviour confirmed against yt-dlp 2026.08.19 (Windows, `yt-dlp.exe`):
//! - `--progress-template "download:YMD|%(progress)j"` prints the progress dict as one JSON line
//!   on **stdout** (`info_dict` stripped; `speed`/`eta` are `null` until known).
//! - `--print` implies `--quiet`, so the `postprocess:` progress template is written to
//!   **stderr** (yt-dlp's "screen" stream in quiet mode). Readers must parse markers on both streams.
//! - `--print before_dl:...` / `after_move:...` do not imply `--simulate` (later stages than
//!   `video`), so no `--no-simulate` is needed; it is passed anyway to stay explicit.
//! - Everything after `--` is a URL: `-- -notanoption` yields "'-notanoption' is not a valid URL".
//! - `%(playlist_index)s` is zero-padded to the playlist size ("08", "10").
//! - `--download-sections "*3-10"` downloads only that range through ffmpeg (yt-dlp's own
//!   downloader, so aria2c is not used); `--force-keyframes-at-cuts` re-encodes around the cuts
//!   so the file starts and ends where asked instead of on the nearest keyframe.

use crate::deps::{jsruntime, Tools};
use crate::model::{
    AudioFormat, AudioOptions, Clip, IpVersion, MediaKind, NetworkSettings, Preset, VideoContainer,
};
use crate::settings::{fit_height, mark, DEFAULT_FILENAME_TEMPLATE, FIT_HEIGHTS};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Marker prefixes ymd parses from yt-dlp output.
pub const PROGRESS_PREFIX: &str = "YMD|";
pub const FILE_PREFIX: &str = "YMD_FILE|";
pub const META_PREFIX: &str = "YMD_META|";
/// `YMD_ITEM|<position in queue>|<items in queue>` (playlists only; `NA` otherwise).
pub const ITEM_PREFIX: &str = "YMD_ITEM|";
/// `YMD_PP|<started|processing|finished>|<PostProcessor name>` (stderr).
pub const PP_PREFIX: &str = "YMD_PP|";

pub const PROGRESS_TEMPLATE: &str = "download:YMD|%(progress)j";
pub const PP_TEMPLATE: &str = "postprocess:YMD_PP|%(progress.status)s|%(progress.postprocessor)s";
/// Titles and paths are printed as JSON strings (`j`): a page picks its own title, and a raw
/// line break in it could otherwise start a line that looks like another marker.
pub const META_PRINT: &str = "before_dl:YMD_META|%(title)j";
pub const ITEM_PRINT: &str = "before_dl:YMD_ITEM|%(playlist_autonumber)s|%(n_entries)s";
/// The final path and what the page says about that file: in a playlist each one has its own link.
pub const FILE_PRINT: &str =
    "after_move:YMD_FILE|%(.{filepath,id,title,webpage_url,thumbnail,extractor_key})j";

/// Prefix added to the filename template for playlist downloads: one folder per playlist,
/// items numbered by their playlist position. The folder's name takes at most 200 *bytes*, as the
/// title below: a site allows longer ones than most disks do.
pub const PLAYLIST_TEMPLATE_PREFIX: &str =
    "%(playlist,playlist_id|playlist).200B/%(playlist_index)s - ";
/// Goes into a template that does not name the video's id, so that two videos with the same
/// title never share a file; `jobs::names` takes it off when the download is in its place.
pub const ID_MARK: &str = " [%(id)s]";
/// Fragment concurrency (`-N`).
pub const CONCURRENT_FRAGMENTS: &str = "4";
pub const ARIA2C_ARGS: &str = "aria2c:-x 8 -s 8 -k 1M";

#[derive(Debug, Clone)]
pub struct DownloadSpec<'a> {
    pub url: &'a str,
    pub preset: &'a Preset,
    pub tools: &'a Tools,
    pub output_dir: PathBuf,
    pub tmp_dir: PathBuf,
    pub filename_template: &'a str,
    /// `None` = one video; `Some(empty)` = whole playlist; else `--playlist-items`.
    pub playlist_items: Option<&'a [u32]>,
    /// `--download-archive <path>` when enabled.
    pub archive_file: Option<PathBuf>,
    pub use_aria2c: bool,
    /// Download speed cap in MB/s (`--limit-rate <n>M`, and aria2c's overall limit when it is
    /// the downloader). `None` = unlimited.
    pub limit_rate_mbps: Option<u32>,
    /// Only this time range of the video (already validated); `None` = the whole video.
    pub clip: Option<Clip>,
    /// Proxy, IP version, timeout and retries from settings (already sanitized).
    pub network: &'a NetworkSettings,
    /// Already-built auth args from `auth::args_for` (cookies / netrc-cmd / video password / 2FA).
    pub auth_args: Vec<String>,
}

fn s(v: &str) -> String {
    v.to_string()
}

fn p(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Flags every invocation shares: no user config, no colors, UTF-8 output.
fn base_args() -> Vec<String> {
    vec![
        s("--ignore-config"),
        s("--color"),
        s("never"),
        s("--encoding"),
        s("utf-8"),
    ]
}

/// Full argv (without the program) for a download.
pub fn download_args(spec: &DownloadSpec) -> Vec<String> {
    let mut a = base_args();

    // Machine-readable progress.
    a.extend([
        s("--newline"),
        s("--progress"),
        s("--no-simulate"),
        s("--progress-template"),
        s(PROGRESS_TEMPLATE),
        s("--progress-template"),
        s(PP_TEMPLATE),
        s("--print"),
        s(META_PRINT),
        s("--print"),
        s(ITEM_PRINT),
        s("--print"),
        s(FILE_PRINT),
    ]);

    // Where files go.
    let template = template_or_default(spec.filename_template);
    let template = if marks_id(template) {
        before_ext(template, ID_MARK)
    } else {
        template.to_string()
    };
    let template = match spec.playlist_items {
        Some(_) => format!("{PLAYLIST_TEMPLATE_PREFIX}{template}"),
        None => template,
    };
    let template = match spec.clip {
        Some(clip) => with_clip_suffix(&template, clip),
        None => template,
    };
    // Next to the one it is another format of: with the same name, yt-dlp would take that one for it.
    let template = match mark(spec.preset) {
        Some(mark) => before_ext(&template, &format!(" ({mark})")),
        None => template,
    };
    a.extend([
        s("-P"),
        format!("home:{}", p(&spec.output_dir)),
        s("-P"),
        format!("temp:{}", p(&spec.tmp_dir)),
        s("-o"),
        template,
        s("--windows-filenames"),
        s("-N"),
        s(CONCURRENT_FRAGMENTS),
    ]);
    if let Some(archive) = &spec.archive_file {
        a.extend([s("--download-archive"), p(archive)]);
    }
    let rate = spec.limit_rate_mbps.filter(|n| *n > 0);
    if let Some(n) = rate {
        a.extend([s("--limit-rate"), format!("{n}M")]);
    }

    a.extend(network_args(spec.network));
    a.extend(tool_args(spec.tools));
    // A section is cut by ffmpeg while it downloads: aria2c cannot do that.
    if spec.use_aria2c && spec.clip.is_none() {
        if let Some(aria) = &spec.tools.aria2c {
            a.extend([
                s("--downloader"),
                p(aria),
                s("--downloader-args"),
                aria2c_args(rate),
            ]);
        }
    }

    a.extend(format_args(spec.preset));
    a.extend(postprocess_args(spec.preset));
    a.extend(playlist_args(spec.playlist_items));
    if let Some(clip) = spec.clip {
        a.extend(clip_args(clip));
    }
    a.extend(spec.auth_args.iter().cloned());

    a.push(s("--"));
    a.push(spec.url.to_string());
    a
}

/// `--download-sections *<start>-<end>` (seconds) and `--force-keyframes-at-cuts`.
pub fn clip_args(clip: Clip) -> Vec<String> {
    vec![
        s("--download-sections"),
        format!("*{}-{}", seconds_arg(clip.start), seconds_arg(clip.end)),
        s("--force-keyframes-at-cuts"),
    ]
}

/// Seconds for `--download-sections`: at most 3 decimals, no trailing zeros or dot
/// (`3`, `90.5`, `1.235`).
pub fn seconds_arg(secs: f64) -> String {
    let fixed = format!("{:.3}", secs.max(0.0));
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        s("0")
    } else {
        trimmed.to_string()
    }
}

/// Clock time for a file name, whole seconds, with `.` instead of `:` so it is valid on
/// Windows: `1.30`, `0.05`, `1.02.03` (hours as `h.mm.ss`).
fn clock_for_name(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let (h, m, sec) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}.{m:02}.{sec:02}")
    } else {
        format!("{m}.{sec:02}")
    }
}

/// Suffix that tells a section apart from the whole video in the file name: ` [1.30-2.45]`.
pub fn clip_suffix(clip: Clip) -> String {
    format!(
        " [{}-{}]",
        clock_for_name(clip.start),
        clock_for_name(clip.end)
    )
}

/// Puts [`clip_suffix`] right before the template's final `.%(ext)s`, or at the end when the
/// template does not end with it. The user's template setting itself is never changed.
pub fn with_clip_suffix(template: &str, clip: Clip) -> String {
    before_ext(template, &clip_suffix(clip))
}

const EXT_FIELD: &str = ".%(ext)s";

fn before_ext(template: &str, suffix: &str) -> String {
    match template.strip_suffix(EXT_FIELD) {
        Some(stem) => format!("{stem}{suffix}{EXT_FIELD}"),
        None => format!("{template}{suffix}"),
    }
}

fn template_or_default(template: &str) -> &str {
    if template.trim().is_empty() {
        DEFAULT_FILENAME_TEMPLATE
    } else {
        template
    }
}

/// Whether [`download_args`] adds [`ID_MARK`] to this template: it does not name the id, and it
/// ends with the extension, so there is a place for it.
pub fn marks_id(template: &str) -> bool {
    let template = template_or_default(template);
    !template.contains("%(id)") && template.ends_with(EXT_FIELD)
}

/// `--downloader-args` value for aria2c. With a speed cap it is handed to aria2c explicitly, so
/// the cap holds whichever downloader runs (the value equals `--limit-rate`'s, so a duplicate
/// forwarded by yt-dlp is harmless).
pub fn aria2c_args(limit_rate_mbps: Option<u32>) -> String {
    match limit_rate_mbps {
        Some(n) => format!("{ARIA2C_ARGS} --max-overall-download-limit={n}M"),
        None => ARIA2C_ARGS.to_string(),
    }
}

/// What a copy of a video is made of: something that says its size, as what was offered
/// (`telegram::chat::fit`), because the rest can take several times more. In stereo: surround sound
/// takes as much as the video.
///
/// A site can say the exact size of a quality and the approximate one of a taller one, or of its
/// sound. So it looks first among the ones as tall as what was asked for, whatever they say.
fn fit_format(height: u32) -> String {
    let sized = |what: &str| {
        let [exact, about] =
            ["filesize", "filesize_approx"].map(|size| format!("{what}[{size}>0]"));
        format!("{exact}/{about}")
    };
    let up_to = format!("[height<={height}]");
    let lower = FIT_HEIGHTS.into_iter().find(|lower| *lower < height);
    let as_tall = lower.map(|lower| format!("{up_to}[height>{lower}]"));
    let sound = sized("ba[audio_channels<=?2]");
    let mut formats = String::new();
    for tall in as_tall.iter().chain([&up_to]) {
        let (video, whole) = (sized(&format!("bv*{tall}")), sized(&format!("b{tall}")));
        formats += &format!("({video})+({sound})/{whole}/");
    }
    format!("{formats}bv*{up_to}+ba/b{up_to}")
}

/// `-f` / `-S` / merge or audio extraction for a preset.
pub fn format_args(preset: &Preset) -> Vec<String> {
    match preset.kind {
        MediaKind::Video => {
            let v = &preset.video;
            let format = match (fit_height(&preset.id), v.max_height) {
                (Some(h), _) => fit_format(h),
                (None, Some(h)) => format!("bv*[height<={h}]+ba/b[height<={h}]"),
                (None, None) => s("bv*+ba/b"),
            };
            let sort = match v.container {
                VideoContainer::Mp4 => "res,ext:mp4:m4a",
                VideoContainer::Webm => "res,ext:webm:webm",
                VideoContainer::Mkv | VideoContainer::Any => "res",
            };
            let mut a = vec![s("-f"), format, s("-S"), s(sort)];
            let merge = match v.container {
                VideoContainer::Mp4 => Some("mp4"),
                VideoContainer::Mkv => Some("mkv"),
                VideoContainer::Webm => Some("webm"),
                VideoContainer::Any => None,
            };
            if let Some(m) = merge {
                a.extend([s("--merge-output-format"), s(m)]);
            }
            a
        }
        MediaKind::Audio => {
            let au = &preset.audio;
            let mut a = vec![s("-f"), s("ba/b"), s("-x")];
            let fmt = match au.format {
                AudioFormat::Best => None,
                AudioFormat::Mp3 => Some("mp3"),
                AudioFormat::M4a => Some("m4a"),
                AudioFormat::Opus => Some("opus"),
                AudioFormat::Flac => Some("flac"),
            };
            // `Best` keeps the original stream (no re-encode), so quality is meaningless there.
            if let Some(f) = fmt {
                a.extend([s("--audio-format"), s(f)]);
                if !au.quality.trim().is_empty() {
                    a.extend([s("--audio-quality"), au.quality.trim().to_string()]);
                }
            }
            a
        }
    }
}

/// `--parse-metadata` rule for "Split artist and title". It runs at `post_process` (after the
/// filename is fixed, before the metadata is embedded), so only the tags change. Titles not
/// shaped "Artist - Title" (a hyphen, en dash or em dash between spaces) are left as they are:
/// yt-dlp prints "Could not interpret 'title' as …" and keeps going.
pub const SPLIT_ARTIST_TITLE: &str = r"post_process:title:(?P<artist>.+?)\s+[-–—]\s+(?P<title>.+)";
/// `--parse-metadata` rule that keeps the channel out of the artist tag of audio presets.
/// `--embed-metadata` falls back to `uploader` / `uploader_id` when the video has no artist,
/// which tags songs with the channel name ("Contributing artists" in Windows Explorer). Setting
/// `meta_artist` from the real artist fields only (empty when there is none, which drops the
/// tag) overrides that fallback. It runs after [`SPLIT_ARTIST_TITLE`], so a split artist wins.
pub const ARTIST_WITHOUT_UPLOADER: &str = r"post_process:%(artist,creator|)s:(?P<meta_artist>.*)";
/// `--convert-thumbnails` mapping for "Square cover". yt-dlp skips the conversion (and with it
/// the crop below) when the thumbnail already has the target format, so JPEG thumbnails become
/// PNG and everything else becomes JPEG.
pub const SQUARE_COVER_FORMAT: &str = "jpg>png/jpeg>png/jpg";
/// `--ppa` for "Square cover": center-crop to the shorter side while converting the thumbnail.
/// yt-dlp splits the value with shlex (the double quotes keep the filter as one argument) and
/// ffmpeg's filter parser reads the single quotes (so the commas are not filter separators).
pub const SQUARE_COVER_PPA: &str =
    r#"ThumbnailsConvertor+ffmpeg_o:-vf "crop='min(iw,ih)':'min(iw,ih)'""#;
/// ffmpeg output options for "Normalize volume": single-pass EBU R128 loudnorm to -14 LUFS.
/// loudnorm upsamples to 192 kHz internally, so the output rate is set explicitly.
pub const NORMALIZE_VOLUME_FILTER: &str = "-af loudnorm=I=-14:TP=-1.5:LRA=11 -ar 48000";

/// `--ppa` for "Normalize volume", applied while yt-dlp extracts the audio (`ExtractAudio`).
///
/// When the downloaded codec already matches the chosen format (opus → Opus, AAC → M4A, …),
/// yt-dlp stream-copies (`-acodec copy`), and ffmpeg rejects a filter on a copied stream. The
/// encoder and quality are therefore repeated after the filter, mirroring yt-dlp 2026.08's
/// `FFmpegExtractAudioPP._quality_args`, so the audio is always re-encoded as the preset says
/// (when yt-dlp already re-encodes, the repeated options are the same ones). `None` for
/// `AudioFormat::Best`, which keeps the original stream. If the downloaded file already has the
/// target extension and codec (an .mp3 for MP3), yt-dlp skips extraction and the volume is kept.
pub fn normalize_volume_ppa(audio: &AudioOptions) -> Option<String> {
    use std::fmt::Write;
    let encoder = match audio.format {
        AudioFormat::Best => return None,
        AudioFormat::Mp3 => "libmp3lame",
        AudioFormat::M4a => "aac",
        AudioFormat::Opus => "libopus",
        AudioFormat::Flac => "flac",
    };
    let mut v = format!("ExtractAudio:{NORMALIZE_VOLUME_FILTER} -c:a {encoder}");
    // yt-dlp's default `--audio-quality` is 5; "320K" means 320 (a bitrate above 10).
    let q = audio.quality.trim().trim_end_matches(['k', 'K']);
    let q: f64 = if q.is_empty() {
        5.0
    } else {
        q.parse().unwrap_or(5.0)
    };
    if q > 10.0 {
        let _ = write!(v, " -b:a {q}k");
    } else {
        let limits = match audio.format {
            AudioFormat::Mp3 => Some((10.0, 0.0)),
            AudioFormat::M4a => Some((0.1, 4.0)),
            _ => None,
        };
        if let Some((worst, best)) = limits {
            // Rounded so float noise (0.10000000000000009) stays out of the argv.
            let scaled: f64 = ((best + (worst - best) * (q / 10.0)) * 1000.0).round() / 1000.0;
            let _ = write!(v, " -q:a {scaled}");
        }
    }
    Some(v)
}

/// Embedding, SponsorBlock and the audio tidy-up options.
///
/// The audio-only options are ignored for video presets, and each one only applies when it can
/// have an effect: splitting the title needs embedded metadata, the square cover needs an
/// embedded thumbnail, and loudness normalization needs a re-encode (not `AudioFormat::Best`).
/// Audio presets that embed metadata never tag the channel as the artist.
/// Each `--ppa` is scoped to its own postprocessor, so neither reaches the other nor
/// SponsorBlock's `ModifyChapters`.
pub fn postprocess_args(preset: &Preset) -> Vec<String> {
    let pp = &preset.postprocess;
    let mut a = Vec::new();
    if pp.embed_thumbnail {
        a.push(s("--embed-thumbnail"));
    }
    if pp.embed_metadata {
        a.push(s("--embed-metadata"));
    }
    if pp.embed_subs && preset.kind == MediaKind::Video {
        a.push(s("--embed-subs"));
        if !pp.sub_langs.trim().is_empty() {
            a.extend([s("--sub-langs"), pp.sub_langs.trim().to_string()]);
        }
    }
    let cats: Vec<&str> = pp
        .sponsorblock_remove
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .collect();
    if !cats.is_empty() {
        a.extend([s("--sponsorblock-remove"), cats.join(",")]);
    }
    if preset.kind == MediaKind::Audio {
        if pp.embed_metadata {
            if pp.split_artist_title {
                a.extend([s("--parse-metadata"), s(SPLIT_ARTIST_TITLE)]);
            }
            a.extend([s("--parse-metadata"), s(ARTIST_WITHOUT_UPLOADER)]);
        }
        if pp.square_cover && pp.embed_thumbnail {
            a.extend([
                s("--convert-thumbnails"),
                s(SQUARE_COVER_FORMAT),
                s("--ppa"),
                s(SQUARE_COVER_PPA),
            ]);
        }
        if pp.normalize_volume {
            if let Some(ppa) = normalize_volume_ppa(&preset.audio) {
                a.extend([s("--ppa"), ppa]);
            }
        }
    }
    a
}

/// `1-3,7`: thousands of numbers one by one would not fit in a command line on Windows. The order
/// stays as it is.
fn ranges(items: &[u32]) -> String {
    items
        .chunk_by(|a, b| a.checked_add(1) == Some(*b))
        .map(|run| match run {
            [first, .., last] => format!("{first}-{last}"),
            one => one.iter().map(u32::to_string).collect(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn playlist_args(items: Option<&[u32]>) -> Vec<String> {
    match items {
        // A link can be only a list, and then the first one has no say: it is limited to one.
        None => ["--no-playlist", "--playlist-items", "1"].map(s).into(),
        Some([]) => vec![s("--yes-playlist")],
        Some(items) => {
            vec![s("--yes-playlist"), s("--playlist-items"), ranges(items)]
        }
    }
}

/// argv for `probe`: `-J` (+ `--flat-playlist`), plus tools and auth args.
///
/// `--no-playlist` makes an ambiguous `watch?v=…&list=…` URL resolve to the single video,
/// while a pure playlist URL still returns the playlist (with flat entries).
pub fn probe_args(
    url: &str,
    tools: &Tools,
    network: &NetworkSettings,
    auth_args: &[String],
) -> Vec<String> {
    let mut a = base_args();
    // Warnings stay on: a site that limits the connection may only say so there (`errors`).
    a.extend([s("-J"), s("--flat-playlist"), s("--no-playlist")]);
    a.extend(network_args(network));
    a.extend(tool_args(tools));
    a.extend(auth_args.iter().cloned());
    a.push(s("--"));
    a.push(url.to_string());
    a
}

/// The site is asked once: insisting only makes its limits last longer.
const NO_RETRIES: [&str; 6] = [
    "--retries",
    "0",
    "--fragment-retries",
    "0",
    "--extractor-retries",
    "0",
];

/// Caption formats ymd reads, best first: `json3` (YouTube) has a time for every word.
pub const CAPTION_FORMATS: [&str; 3] = ["json3", "vtt", "srt"];
/// Name of the captions file, before the language and the extension yt-dlp adds.
pub const CAPTION_NAME: &str = "captions";
/// Largest captions file ymd takes.
pub const CAPTION_MAX_BYTES: u64 = 20 * 1024 * 1024;

/// argv to read what the site says of one video, its captions among it. The formats are not
/// needed, so a video without them is no error.
pub fn info_args(
    url: &str,
    tools: &Tools,
    network: &NetworkSettings,
    auth_args: &[String],
) -> Vec<String> {
    let mut a = base_args();
    a.extend(["-J", "--no-playlist", "--ignore-no-formats-error"].map(s));
    a.extend(network_args(network));
    a.extend(tool_args(tools));
    a.extend(auth_args.iter().cloned());
    a.extend(NO_RETRIES.map(s));
    a.push(s("--"));
    a.push(url.to_string());
    a
}

/// One caption track of a video whose data is already in `info`.
pub struct CaptionSpec<'a> {
    /// What `-J` printed (`--load-info-json`), so the site is not asked again.
    pub info: &'a Path,
    /// Where `captions.<key>.<ext>` goes.
    pub dir: &'a Path,
    /// The track's name in `subtitles` or `automatic_captions`.
    pub key: &'a str,
    pub auto: bool,
}

/// argv to download one caption track and nothing else.
pub fn caption_args(
    spec: &CaptionSpec,
    tools: &Tools,
    network: &NetworkSettings,
    auth_args: &[String],
) -> Vec<String> {
    let mut a = base_args();
    a.extend([
        s("--load-info-json"),
        p(spec.info),
        s("--skip-download"),
        s("--ignore-no-formats-error"),
        s(if spec.auto {
            "--write-auto-subs"
        } else {
            "--write-subs"
        }),
        // yt-dlp takes each language for a regular expression.
        s("--sub-langs"),
        regex::escape(spec.key),
        s("--sub-format"),
        CAPTION_FORMATS.join("/"),
        s("--max-filesize"),
        CAPTION_MAX_BYTES.to_string(),
        s("-P"),
        format!("home:{}", p(spec.dir)),
        s("-o"),
        format!("{CAPTION_NAME}.%(ext)s"),
    ]);
    a.extend(network_args(network));
    a.extend(tool_args(tools));
    a.extend(auth_args.iter().cloned());
    a.extend(NO_RETRIES.map(s));
    a
}

/// Network flags shared by downloads, link analysis and the cookie test: `--proxy <url>`,
/// `-4`/`-6`, `--socket-timeout N`, `--retries N --fragment-retries N`. Defaults add nothing.
///
/// The proxy comes from `settings::sanitize` (`scheme://host[:port]`, never credentials).
/// TLS certificate checks are never relaxed.
pub fn network_args(n: &NetworkSettings) -> Vec<String> {
    let mut a = Vec::new();
    if let Some(proxy) = n.proxy.as_deref().filter(|p| !p.is_empty()) {
        a.extend([s("--proxy"), s(proxy)]);
    }
    match n.ip_version {
        IpVersion::Auto => {}
        IpVersion::V4 => a.push(s("-4")),
        IpVersion::V6 => a.push(s("-6")),
    }
    if let Some(t) = n.socket_timeout_s {
        a.extend([s("--socket-timeout"), t.to_string()]);
    }
    if let Some(r) = n.retries {
        a.extend([
            s("--retries"),
            r.to_string(),
            s("--fragment-retries"),
            r.to_string(),
        ]);
    }
    a
}

/// Shared tool flags: `--ffmpeg-location`, `--js-runtimes`, `--no-js-runtimes` reset, etc.
///
/// yt-dlp only enables `deno` by default; when ymd picked a runtime it clears the defaults and
/// enables exactly that one (so the managed Node.js, or a system runtime, is actually used).
pub fn tool_args(tools: &Tools) -> Vec<String> {
    let mut a = Vec::new();
    if let Some(dir) = &tools.ffmpeg_dir {
        a.extend([s("--ffmpeg-location"), p(dir)]);
    }
    if let Some(rt) = &tools.js_runtime {
        a.extend([
            s("--no-js-runtimes"),
            s("--js-runtimes"),
            jsruntime::ytdlp_arg(rt),
        ]);
    }
    a
}

/// Environment for every yt-dlp child: force UTF-8 I/O, and put optional helpers that yt-dlp
/// only finds on `PATH` (AtomicParsley, aria2c) in front of it.
pub fn child_env(tools: &Tools) -> Vec<(OsString, OsString)> {
    let mut env = vec![
        (OsString::from("PYTHONUTF8"), OsString::from("1")),
        (OsString::from("PYTHONIOENCODING"), OsString::from("utf-8")),
    ];
    let extra: Vec<PathBuf> = [&tools.atomicparsley, &tools.aria2c]
        .into_iter()
        .flatten()
        .filter_map(|exe| exe.parent().map(Path::to_path_buf))
        .filter(|d| !d.as_os_str().is_empty())
        .collect();
    if !extra.is_empty() {
        let current = std::env::var_os("PATH").unwrap_or_default();
        let dirs = extra
            .into_iter()
            .chain(std::env::split_paths(&current).collect::<Vec<_>>());
        if let Ok(joined) = std::env::join_paths(dirs) {
            env.push((OsString::from("PATH"), joined));
        }
    }
    env
}

#[cfg(test)]
mod tests;
