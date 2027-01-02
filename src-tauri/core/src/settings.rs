//! Settings + presets persisted as JSON in the config dir. Owner: data agent (D).
//! Unknown/missing fields fall back to defaults (forward/backward compatible); writes are atomic.
//!
//! ## Loading
//! The file is merged over the defaults at the `serde_json::Value` level, field by field:
//! unknown fields are dropped, missing fields keep their default, and a field whose value
//! does not deserialize (wrong type, unknown enum tag) falls back to its default without
//! discarding its siblings. A file that can't be read, or is not valid JSON, is renamed to
//! `settings.json.bak-<timestamp>` and the defaults are returned.
//!
//! ## Builtin presets
//! Builtins are re-materialized from code on every load/sanitize so their format logic
//! stays current across app updates. The user may still customise a builtin's
//! `postprocess` and `output_dir`; those two fields are carried over by id. Every other
//! field (name, kind, video, audio) comes from code. A builtin that the user deleted comes
//! back. Custom presets are kept as-is (after validation), after the builtins.

use crate::model::{
    AudioFormat, AudioOptions, ClipboardWatch, CookieSource, Density, Language, MediaKind,
    NetworkSettings, PostProcess, Preset, Radius, Settings, ThemeMode, ThemeSettings,
    UpdateChannel, VideoContainer, VideoOptions,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Default output template. `.180B` truncates the title to 180 *bytes* (yt-dlp's `B`
/// precision modifier), so multi-byte titles cannot push a file name past the 255-byte
/// component limit / Windows `MAX_PATH` once the id and extension are appended.
pub const DEFAULT_FILENAME_TEMPLATE: &str = "%(title).180B.%(ext)s";

/// Format of the settings file; one without a number is the first. In 2 the default template
/// stopped naming the video's id.
const FILE_VERSION: u64 = 2;
/// Default template of the first format.
const FIRST_FILENAME_TEMPLATE: &str = "%(title).180B [%(id)s].%(ext)s";
pub const DEFAULT_PRESET_ID: &str = "best";
pub const CONCURRENCY_MIN: u32 = 1;
pub const CONCURRENCY_MAX: u32 = 8;
/// Speed cap bounds in MB/s; anything outside means unlimited.
pub const LIMIT_RATE_MIN: u32 = 1;
pub const LIMIT_RATE_MAX: u32 = 1000;
/// `--socket-timeout` bounds in seconds; anything outside means yt-dlp's default.
pub const SOCKET_TIMEOUT_MIN: u32 = 1;
pub const SOCKET_TIMEOUT_MAX: u32 = 300;
/// `--retries` / `--fragment-retries` upper bound; anything above means yt-dlp's default.
pub const RETRIES_MAX: u32 = 50;
/// Proxy schemes ymd accepts. `socks5h` / `socks4a` resolve host names on the proxy.
pub const PROXY_SCHEMES: [&str; 6] = ["http", "https", "socks4", "socks4a", "socks5", "socks5h"];
pub const FONT_SCALE_MIN: f64 = 0.875;
pub const FONT_SCALE_MAX: f64 = 1.25;

/// Defaults: Videos/Music system folders, concurrency 3, nightly channel, auto-update on,
/// cookies off, builtin presets, theme = system.
pub fn defaults(video_dir: &Path, audio_dir: &Path) -> Settings {
    Settings {
        language: Language::System,
        theme: ThemeSettings {
            mode: ThemeMode::System,
            accent: None,
            density: Density::Comfortable,
            radius: Radius::Soft,
            font_scale: 1.0,
        },
        video_dir: video_dir.to_string_lossy().into_owned(),
        audio_dir: audio_dir.to_string_lossy().into_owned(),
        ask_each_time: false,
        filename_template: DEFAULT_FILENAME_TEMPLATE.to_string(),
        concurrency: 3,
        bin_dir: None,
        ytdlp_channel: UpdateChannel::Nightly,
        auto_update: true,
        use_download_archive: false,
        use_aria2c: false,
        cookies: CookieSource::None,
        presets: builtin_presets(),
        default_preset_id: DEFAULT_PRESET_ID.to_string(),
        onboarded: false,
        clipboard_watch: ClipboardWatch::Known,
        close_to_tray: true,
        tray_hint_shown: false,
        limit_rate_mbps: None,
        notify_downloads: true,
        network: NetworkSettings::default(),
    }
}

fn default_postprocess() -> PostProcess {
    PostProcess {
        embed_thumbnail: true,
        embed_metadata: true,
        embed_subs: false,
        sub_langs: String::new(),
        sponsorblock_remove: Vec::new(),
        split_artist_title: false,
        square_cover: false,
        normalize_volume: false,
    }
}

fn video_preset(id: &str, name: &str, max_height: Option<u32>) -> Preset {
    Preset {
        id: id.to_string(),
        name: name.to_string(),
        kind: MediaKind::Video,
        video: VideoOptions {
            max_height,
            container: VideoContainer::Mp4,
        },
        audio: AudioOptions {
            format: AudioFormat::Best,
            quality: "0".to_string(),
        },
        postprocess: default_postprocess(),
        output_dir: None,
        builtin: true,
    }
}

fn audio_preset(id: &str, name: &str, format: AudioFormat, quality: &str) -> Preset {
    Preset {
        id: id.to_string(),
        name: name.to_string(),
        kind: MediaKind::Audio,
        video: VideoOptions {
            max_height: None,
            container: VideoContainer::Mp4,
        },
        audio: AudioOptions {
            format,
            quality: quality.to_string(),
        },
        postprocess: default_postprocess(),
        output_dir: None,
        builtin: true,
    }
}

/// Builtin presets: best, mp4-1080, mp4-720, mp3-320, m4a, audio-original.
///
/// Ids are stable (the UI maps them to i18n keys); `name` is a Spanish-neutral fallback.
/// `best` uses container Mp4: the args builder sorts with `-S res,ext:mp4:m4a` and merges
/// with `--merge-output-format mp4`, which is a remux (no re-encode) and yields the most
/// widely playable file while still picking the highest resolution available.
pub fn builtin_presets() -> Vec<Preset> {
    vec![
        video_preset("best", "Mejor calidad", None),
        video_preset("mp4-1080", "MP4 1080p", Some(1080)),
        video_preset("mp4-720", "MP4 720p", Some(720)),
        audio_preset("mp3-320", "MP3 320", AudioFormat::Mp3, "320K"),
        // AAC in an m4a container; YouTube already serves AAC, so this usually remuxes only.
        audio_preset("m4a", "M4A (AAC)", AudioFormat::M4a, "0"),
        audio_preset(
            "audio-original",
            "Audio original (m4a/opus)",
            AudioFormat::Best,
            "0",
        ),
    ]
}

/// Heights of the copies of a video, the best one first: what the chat of Telegram offers when a
/// video is too large for it, or when it is asked for in another quality. They are not in the
/// settings.
pub const FIT_HEIGHTS: [u32; 8] = [2160, 1440, 1080, 720, 480, 360, 240, 144];
const FIT: &str = "fit-";
/// Before the id of a preset of sound, or of one of the person's: the same, for whoever has the video
/// in another format.
const OTHER: &str = "other-";
/// Bytes of the name of a preset that are in the name of a file.
const MARK_BYTES: usize = 40;

/// The id of the preset for a copy of a video.
pub fn fit_id(height: u32) -> String {
    format!("{FIT}{height}")
}

/// The height, if `id` is the one of a copy of a video.
pub fn fit_height(id: &str) -> Option<u32> {
    let height = id.strip_prefix(FIT)?.parse().ok()?;
    FIT_HEIGHTS.contains(&height).then_some(height)
}

/// The preset `id`: one of the person's, or the one of another format ([`other_id`]).
pub fn preset<'a>(settings: &'a Settings, id: &str) -> Option<Cow<'a, Preset>> {
    let named = |id: &str| settings.presets.iter().find(|p| p.id == id);
    if let Some(preset) = named(id) {
        return Some(Cow::Borrowed(preset));
    }
    if let Some(own) = id.strip_prefix(OTHER) {
        // The built-in ones of video have their copies.
        let preset = named(own).filter(|p| p.kind == MediaKind::Audio || !p.builtin)?;
        let id = id.to_owned();
        return Some(Cow::Owned(Preset {
            id,
            ..preset.clone()
        }));
    }
    let height = fit_height(id)?;
    let name = format!("MP4 {height}p");
    Some(Cow::Owned(video_preset(id, &name, Some(height))))
}

/// The id to ask for a video in another format: its file is a new one, whatever there is of it.
/// Takes the id of a copy, the one of a preset of sound, or the one of a preset of the person's.
pub fn other_id(settings: &Settings, id: &str) -> Option<String> {
    if fit_height(id).is_some() {
        return Some(id.to_owned());
    }
    let other = format!("{OTHER}{id}");
    preset(settings, &other).map(|_| other)
}

/// The preset to always get what `id` asked for as another format. Nothing if it did not.
pub fn usual_id(settings: &Settings, id: &str) -> Option<String> {
    if let Some(own) = id.strip_prefix(OTHER) {
        return Some(own.to_owned());
    }
    let height = fit_height(id)?;
    let same = |p: &&Preset| p.builtin && p.video.max_height == Some(height);
    let own = settings.presets.iter().find(same);
    Some(own.map_or(id, |p| &p.id).to_owned())
}

/// The id to get what `id` asks for when yt-dlp skips the video because it downloaded it once.
/// Nothing if that one was not skipped, or if any quality of the video is good for it.
pub fn anew_id(settings: &Settings, id: &str) -> Option<String> {
    if usual_id(settings, id).is_some() {
        return None;
    }
    other_id(settings, id).or_else(|| {
        let height = preset(settings, id)?.video.max_height?;
        FIT_HEIGHTS.contains(&height).then(|| fit_id(height))
    })
}

/// The presets that make the same file as this one of another format. Not for one of the person's,
/// which may have been another when it made one.
pub fn same_as(settings: &Settings, id: &str) -> Option<[String; 2]> {
    let usual = usual_id(settings, id)?;
    let builtin = preset(settings, &usual).is_some_and(|p| p.builtin);
    builtin.then(|| [id.to_owned(), usual])
}

/// What the name of a file says of its format, for yt-dlp not to take another one for it. Only when
/// it was asked for as another format.
pub fn mark(preset: &Preset) -> Option<String> {
    if let Some(height) = fit_height(&preset.id) {
        return Some(format!("{height}p"));
    }
    preset.id.strip_prefix(OTHER)?;
    if preset.builtin {
        return Some(audio_mark(&preset.audio));
    }
    // Two of the person's can only differ in the rest. The name is free text, and here it is part
    // of a template of yt-dlp.
    let mut bytes = 0;
    let fits = |c: &char| {
        bytes += c.len_utf8();
        bytes <= MARK_BYTES
    };
    let plain = |c: &char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '+');
    let name: String = preset.name.chars().filter(plain).take_while(fits).collect();
    let name = name.trim();
    let mark = match (preset.kind, preset.video.max_height) {
        (MediaKind::Audio, _) => audio_mark(&preset.audio),
        // Its container is not always the one it asks for, and the extension says it. Without a name
        // it has to be another than the one of the copy of that height.
        (MediaKind::Video, None) => "video".to_owned(),
        (MediaKind::Video, Some(height)) if name.is_empty() => format!("video {height}p"),
        (MediaKind::Video, Some(height)) => format!("{height}p"),
    };
    Some(match name {
        "" => mark,
        name => format!("{name}, {mark}"),
    })
}

fn audio_mark(audio: &AudioOptions) -> String {
    let format = match audio.format {
        AudioFormat::Best => return "original".to_owned(),
        AudioFormat::Mp3 => "MP3",
        AudioFormat::M4a => "M4A",
        AudioFormat::Opus => "Opus",
        AudioFormat::Flac => "FLAC",
    };
    match audio.quality.as_str() {
        // The best one there is.
        "" | "0" => format.to_owned(),
        quality => match quality.strip_suffix('K') {
            Some(rate) => format!("{format} {rate}k"),
            None => format!("{format} V{quality}"),
        },
    }
}

pub fn load(file: &Path, defaults: Settings) -> Settings {
    let user = match std::fs::read(file) {
        Ok(raw) => serde_json::from_slice::<Map<String, Value>>(&raw).map_err(Into::into),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return sanitize(defaults),
        Err(e) => Err(e),
    };
    let mut user = match user {
        Ok(user) => Value::Object(user),
        Err(why) => {
            // Also when it only could not be read: the next save would write over it.
            match crate::paths::set_aside(file) {
                Ok(aside) => log::warn!(
                    "settings: cannot read them, starting from the defaults; the file is now {}: {why}",
                    aside.display()
                ),
                Err(e) => log::warn!("settings: cannot read them ({why}) nor set them aside: {e}"),
            }
            return sanitize(defaults);
        }
    };
    update_format(&mut user);
    let merged = merge_settings(&defaults, user);
    let mut out = sanitize(merged);
    // Empty folders on disk fall back to the platform defaults.
    if out.video_dir.is_empty() {
        out.video_dir = defaults.video_dir;
    }
    if out.audio_dir.is_empty() {
        out.audio_dir = defaults.audio_dir;
    }
    out
}

/// The folders that the settings name.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    pub downloads: Vec<PathBuf>,
    /// Nothing when it is the one of ymd.
    pub tools: Option<PathBuf>,
}

/// What the settings in `file` chose, for who is not going to open ymd. Nothing is written. Some that
/// are damaged are `InvalidData`. May block (disk).
pub fn chosen_in(file: &Path) -> io::Result<Chosen> {
    let text = match std::fs::read(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Chosen::default()),
        Err(e) => return Err(e),
    };
    let damaged = |e| io::Error::new(io::ErrorKind::InvalidData, e);
    let chosen: Value = serde_json::from_slice(&text).map_err(damaged)?;
    let folder = |key| {
        let folder = PathBuf::from(chosen.get(key)?.as_str()?.trim());
        folder.is_absolute().then_some(folder)
    };
    Ok(Chosen {
        downloads: ["videoDir", "audioDir"]
            .into_iter()
            .filter_map(folder)
            .collect(),
        tools: folder("binDir"),
    })
}

/// Brings a document of an older ymd up to [`FILE_VERSION`]. The template it calls the default
/// was never chosen by anyone, so it follows the new one; whoever picks it later keeps it.
fn update_format(user: &mut Value) {
    let version = user.get("version").and_then(Value::as_u64).unwrap_or(1);
    if version >= 2 {
        return;
    }
    if let Some(template) = user.get_mut("filenameTemplate") {
        if template == FIRST_FILENAME_TEMPLATE {
            *template = DEFAULT_FILENAME_TEMPLATE.into();
        }
    }
}

pub fn save(file: &Path, settings: &Settings) -> anyhow::Result<()> {
    use anyhow::Context;
    #[derive(serde::Serialize)]
    struct Document<'a> {
        version: u64,
        #[serde(flatten)]
        settings: &'a Settings,
    }
    let dir = match file.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => std::path::PathBuf::from("."),
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let json = serde_json::to_vec_pretty(&Document {
        version: FILE_VERSION,
        settings,
    })?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.json".to_string());
    let tmp = dir.join(format!(".{name}.tmp-{}", uuid::Uuid::new_v4().simple()));
    let result = (|| -> anyhow::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&json)?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, file)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.with_context(|| format!("writing {}", file.display()))
}

/// Validation applied before saving (concurrency 1..=8, font_scale clamp, accent hex,
/// at least one preset, default preset exists, unique preset ids).
pub fn sanitize(settings: Settings) -> Settings {
    let mut s = settings;

    s.concurrency = s.concurrency.clamp(CONCURRENCY_MIN, CONCURRENCY_MAX);
    s.limit_rate_mbps = s
        .limit_rate_mbps
        .filter(|n| (LIMIT_RATE_MIN..=LIMIT_RATE_MAX).contains(n));
    s.network = sanitize_network(std::mem::take(&mut s.network));

    s.theme.font_scale = if s.theme.font_scale.is_finite() {
        s.theme.font_scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX)
    } else {
        1.0
    };
    s.theme.accent = s.theme.accent.as_deref().and_then(normalize_accent);

    s.filename_template = sanitize_template(&s.filename_template);
    s.video_dir = s.video_dir.trim().to_string();
    s.audio_dir = s.audio_dir.trim().to_string();
    s.bin_dir = s
        .bin_dir
        .map(|d| d.trim().to_string())
        .filter(|d| is_local_dir(Path::new(d)));
    if let CookieSource::Browser { profile, .. } = &mut s.cookies {
        *profile = profile
            .take()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
    }

    s.presets = sanitize_presets(std::mem::take(&mut s.presets));

    let wanted = s.default_preset_id.trim().to_string();
    s.default_preset_id = if s.presets.iter().any(|p| p.id == wanted) {
        wanted
    } else {
        // Always there: `sanitize_presets` puts the builtins first.
        DEFAULT_PRESET_ID.to_string()
    };
    s
}

/// Whether ymd accepts `dir` as its tools folder: it runs the programs it finds there, so only
/// an absolute path on this computer will do, not `\\server\share` (a mapped drive is fine).
fn is_local_dir(dir: &Path) -> bool {
    use std::path::{Component, Prefix};
    let network = matches!(
        dir.components().next(),
        Some(Component::Prefix(p))
            if !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    dir.is_absolute() && !network
}

/// Fields only the backend writes survive a save from the UI, whose copy may be older:
/// once the tray notice was shown it stays shown.
pub fn keep_backend_fields(old: &Settings, mut new: Settings) -> Settings {
    new.tray_hint_shown |= old.tray_hint_shown;
    new
}

/// Proxy normalized (or dropped); timeout and retries dropped when out of range.
pub fn sanitize_network(mut n: NetworkSettings) -> NetworkSettings {
    n.proxy = n.proxy.as_deref().and_then(normalize_proxy);
    n.socket_timeout_s = n
        .socket_timeout_s
        .filter(|t| (SOCKET_TIMEOUT_MIN..=SOCKET_TIMEOUT_MAX).contains(t));
    n.retries = n.retries.filter(|r| *r <= RETRIES_MAX);
    n
}

/// `scheme://host[:port]` for a proxy URL ymd accepts, or `None`.
///
/// Accepted: a [`PROXY_SCHEMES`] scheme, a host (name, IPv4 or bracketed IPv6), an optional
/// port, and at most a trailing `/`. Rejected: credentials (`user:pass@`, because ymd keeps no
/// secrets on disk or in yt-dlp's arguments), any other path, a query or fragment, whitespace,
/// control or non-ASCII characters, `\` and `%`. Mirrored by `src/screens/settings/network.ts`.
pub fn normalize_proxy(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty()
        || !raw
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'%')
    {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    let scheme = url.scheme().to_ascii_lowercase();
    if !PROXY_SCHEMES.contains(&scheme.as_str())
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/")
        || url.port() == Some(0)
    {
        return None;
    }
    let host = match url.host()? {
        url::Host::Domain(d) => {
            let d = d.to_ascii_lowercase();
            let ok = !d.is_empty()
                && !d.starts_with(['-', '.'])
                && d.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
            if !ok {
                return None;
            }
            d
        }
        url::Host::Ipv4(ip) => ip.to_string(),
        url::Host::Ipv6(ip) => format!("[{ip}]"),
    };
    Some(match url.port() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

fn normalize_accent(a: &str) -> Option<String> {
    let a = a.trim();
    let hex = a.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_ascii_lowercase()))
}

/// Trimmed template; falls back to the default when empty, absolute, or escaping the
/// target folder through a `..` segment. Relative subfolders (`%(uploader)s/...`) are fine.
pub fn sanitize_template(t: &str) -> String {
    let t = t.trim();
    if t.is_empty() || is_absolute_like(t) || t.split(['/', '\\']).any(|seg| seg.trim() == "..") {
        return DEFAULT_FILENAME_TEMPLATE.to_string();
    }
    t.to_string()
}

fn is_absolute_like(t: &str) -> bool {
    if t.starts_with('/') || t.starts_with('\\') || t.starts_with('~') {
        return true;
    }
    // Windows drive (`C:`), checked on every OS so a synced settings file stays safe.
    let b = t.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// `"0".."10"` (VBR) or a bitrate `\d+K`.
pub fn is_valid_audio_quality(q: &str) -> bool {
    if let Some(n) = q.strip_suffix(['K', 'k']) {
        return !n.is_empty() && n.len() <= 5 && n.bytes().all(|b| b.is_ascii_digit());
    }
    !q.is_empty() && q.len() <= 2 && q.bytes().all(|b| b.is_ascii_digit()) && {
        let n: u32 = q.parse().unwrap_or(99);
        n <= 10
    }
}

fn sanitize_presets(presets: Vec<Preset>) -> Vec<Preset> {
    let mut out = builtin_presets();
    let builtins = out.len();
    let mut seen = HashSet::new();
    for mut p in presets {
        p.id = p.id.trim().to_string();
        if p.id.is_empty() {
            p.id = format!("custom-{}", uuid::Uuid::new_v4().simple());
        }
        match out.iter().position(|o| o.id == p.id) {
            // Only the post-processing and the folder of a builtin can be changed.
            Some(i) if i < builtins => {
                // Dedupe: first occurrence wins.
                if seen.insert(i) {
                    out[i].postprocess = sanitize_postprocess(p.postprocess);
                    out[i].output_dir = clean_dir(p.output_dir);
                }
            }
            Some(_) => {}
            None => {
                p.builtin = false;
                out.push(sanitize_preset(p));
            }
        }
    }
    out
}

fn sanitize_preset(mut p: Preset) -> Preset {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() {
        p.name = p.id.clone();
    }
    if p.video.max_height == Some(0) {
        p.video.max_height = None;
    }
    p.audio.quality = p.audio.quality.trim().to_ascii_uppercase();
    if !is_valid_audio_quality(&p.audio.quality) {
        p.audio.quality = "0".to_string();
    }
    p.postprocess = sanitize_postprocess(p.postprocess);
    p.output_dir = clean_dir(p.output_dir);
    p
}

fn sanitize_postprocess(mut pp: PostProcess) -> PostProcess {
    pp.sub_langs = pp.sub_langs.trim().to_string();
    let mut categories: Vec<String> = Vec::new();
    for c in &pp.sponsorblock_remove {
        let c = c.trim();
        if !c.is_empty() && !categories.iter().any(|seen| seen == c) {
            categories.push(c.to_string());
        }
    }
    pp.sponsorblock_remove = categories;
    pp
}

fn clean_dir(d: Option<String>) -> Option<String> {
    d.map(|d| d.trim().to_string()).filter(|d| !d.is_empty())
}

// ───────────────────────────── JSON-level merge ─────────────────────────────

/// Merge a user JSON document over typed defaults, keeping every field that deserializes.
fn merge_settings(defaults: &Settings, mut user: Value) -> Settings {
    let Ok(mut merged) = serde_json::to_value(defaults) else {
        return defaults.clone();
    };
    // Presets: merge each entry over a template so partial/older presets survive.
    if let Some(obj) = user.as_object_mut() {
        if let Some(Value::Array(items)) = obj.remove("presets") {
            let presets = items.into_iter().filter_map(merge_preset).collect();
            obj.insert("presets".into(), Value::Array(presets));
        }
    }
    let check = |v: &Value| Settings::deserialize(v).is_ok();
    merge_checked(&mut merged, &mut Vec::new(), user, &check);
    Settings::deserialize(merged).unwrap_or_else(|_| defaults.clone())
}

fn merge_preset(user: Value) -> Option<Value> {
    let id = user.get("id")?.as_str()?;
    let template = builtin_presets()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| Preset {
            builtin: false,
            ..video_preset(id, id, None)
        });
    let mut merged = serde_json::to_value(template).ok()?;
    let check = |v: &Value| Preset::deserialize(v).is_ok();
    merge_checked(&mut merged, &mut Vec::new(), user, &check);
    Some(merged)
}

/// Puts `user` in `doc` at `path`, keeping it only if the whole document still passes `check`.
/// When a whole object is rejected, recurse into the keys the default knows about.
fn merge_checked(
    doc: &mut Value,
    path: &mut Vec<String>,
    user: Value,
    check: &dyn Fn(&Value) -> bool,
) {
    let Some(slot) = value_at(doc, path) else {
        return;
    };
    let default = std::mem::replace(slot, user);
    if check(doc) {
        return;
    }
    let Some(slot) = value_at(doc, path) else {
        return;
    };
    if let Value::Object(fields) = std::mem::replace(slot, default) {
        for (key, value) in fields {
            path.push(key);
            merge_checked(doc, path, value, check);
            path.pop();
        }
    }
}

/// The value at `path`; `None` for a key the document does not have.
fn value_at<'a>(doc: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    path.iter().try_fold(doc, |v, key| v.get_mut(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_copy_has_a_preset() {
        let settings = defaults(Path::new("v"), Path::new("a"));
        let copy = preset(&settings, &fit_id(480)).unwrap();
        assert_eq!(
            (&*copy.name, copy.video.max_height),
            ("MP4 480p", Some(480))
        );
        assert_eq!(preset(&settings, "best").unwrap().id, "best");
        for id in [
            "fit-",
            "fit-481",
            "fit--480",
            "fit-480p",
            "480",
            "none",
            "other-",
            "other-none",
            "other-best",
            "other-fit-480",
            "other-other-m4a",
        ] {
            assert!(preset(&settings, id).is_none(), "{id}");
        }
        // Nobody chooses it: it is not in the list.
        assert!(settings.presets.iter().all(|p| fit_height(&p.id).is_none()));
    }

    /// Of the same video there can be several files, and each one says what it is.
    #[test]
    fn another_format_has_a_mark() {
        let mut settings = defaults(Path::new("v"), Path::new("a"));
        let own = |id: &str, name: &str, format, quality| Preset {
            builtin: false,
            ..audio_preset(id, name, format, quality)
        };
        settings.presets.extend([
            own("custom-1", "Para el carro", AudioFormat::Mp3, "128K"),
            own("custom-2", "../%(id)s: \"mío\"", AudioFormat::Mp3, "5"),
            own("custom-3", "%", AudioFormat::Flac, "0"),
            own("custom-4", &"á".repeat(200), AudioFormat::Best, "320K"),
            own_video("custom-5", "Para la tele", Some(1080), VideoContainer::Mkv),
            // It is not the copy of that height.
            own_video("custom-6", "%", Some(480), VideoContainer::Mp4),
            own_video("custom-7", "Todo", None, VideoContainer::Webm),
            own_video("custom-8", "", None, VideoContainer::Any),
        ]);
        let long = format!("{}, original", "á".repeat(MARK_BYTES / 2));
        for (id, expected) in [
            ("fit-2160", "2160p"),
            ("mp3-320", "MP3 320k"),
            ("m4a", "M4A"),
            ("audio-original", "original"),
            ("custom-1", "Para el carro, MP3 128k"),
            ("custom-2", "ids mío, MP3 V5"),
            ("custom-3", "FLAC"),
            ("custom-4", &long),
            ("custom-5", "Para la tele, 1080p"),
            ("fit-480", "480p"),
            ("custom-6", "video 480p"),
            ("custom-7", "Todo, video"),
            ("custom-8", "video"),
        ] {
            let other = other_id(&settings, id).unwrap();
            let marked = mark(&preset(&settings, &other).unwrap());
            assert_eq!(marked.as_deref(), Some(expected), "{id}");
        }
        // The usual download has the name of the video alone.
        assert!(settings.presets.iter().all(|p| mark(p).is_none()));
        for id in ["best", "mp4-1080", "fit-1", "none", ""] {
            assert_eq!(other_id(&settings, id), None, "{id}");
        }
    }

    fn own_video(
        id: &str,
        name: &str,
        max_height: Option<u32>,
        container: VideoContainer,
    ) -> Preset {
        let mut own = video_preset(id, name, max_height);
        (own.builtin, own.video.container) = (false, container);
        own
    }

    #[test]
    fn another_format_can_be_the_usual_one() {
        let mut settings = defaults(Path::new("v"), Path::new("a"));
        let own = own_video("custom-1", "Tele", Some(480), VideoContainer::Mp4);
        settings.presets.push(own);
        for (id, expected) in [
            ("other-m4a", Some("m4a")),
            ("other-custom-1", Some("custom-1")),
            ("fit-1080", Some("mp4-1080")),
            ("fit-480", Some("fit-480")),
            ("m4a", None),
            ("mp4-1080", None),
        ] {
            assert_eq!(usual_id(&settings, id).as_deref(), expected, "{id}");
        }
    }

    #[test]
    fn what_was_skipped_can_be_downloaded_anew() {
        let mut settings = defaults(Path::new("v"), Path::new("a"));
        let own = own_video("custom-1", "Tele", Some(480), VideoContainer::Mkv);
        settings.presets.push(own);
        let anew = |id| anew_id(&settings, id);
        assert_eq!(anew("mp3-320").as_deref(), Some("other-mp3-320"));
        assert_eq!(anew("mp4-1080").as_deref(), Some("fit-1080"));
        assert_eq!(anew("custom-1").as_deref(), Some("other-custom-1"));
        // Any quality is good for it, and the last two are never skipped.
        for id in ["best", "gone", "other-mp3-320", "fit-480"] {
            assert_eq!(anew(id), None, "{id}");
        }
    }

    #[test]
    fn the_same_format_is_not_made_twice() {
        let mut settings = defaults(Path::new("v"), Path::new("a"));
        settings.presets.push(Preset {
            builtin: false,
            ..audio_preset("custom-1", "Una", AudioFormat::Mp3, "128K")
        });
        for (id, expected) in [
            ("other-m4a", Some(["other-m4a", "m4a"])),
            ("fit-1080", Some(["fit-1080", "mp4-1080"])),
            ("fit-480", Some(["fit-480", "fit-480"])),
            ("other-custom-1", None),
            ("m4a", None),
        ] {
            let expected = expected.map(|ids| ids.map(str::to_owned));
            assert_eq!(same_as(&settings, id), expected, "{id}");
        }
    }

    #[test]
    fn audio_quality_rules() {
        for ok in ["0", "5", "10", "320K", "128k", "64K"] {
            assert!(is_valid_audio_quality(ok), "{ok}");
        }
        for bad in ["", "11", "-1", "K", "abc", "320", "3.5", "100", "320KB"] {
            assert!(!is_valid_audio_quality(bad), "{bad}");
        }
    }

    #[test]
    fn template_rules() {
        assert_eq!(
            sanitize_template("  %(title)s.%(ext)s "),
            "%(title)s.%(ext)s"
        );
        assert_eq!(
            sanitize_template("%(uploader)s/%(title)s.%(ext)s"),
            "%(uploader)s/%(title)s.%(ext)s"
        );
        for bad in [
            "",
            "   ",
            "../x.%(ext)s",
            "a/../../x",
            "a\\..\\x",
            "/etc/x",
            "\\\\server\\x",
            "C:\\x",
            "c:x",
            "~/x",
        ] {
            assert_eq!(sanitize_template(bad), DEFAULT_FILENAME_TEMPLATE, "{bad}");
        }
        // `..` inside a name is not traversal.
        assert_eq!(sanitize_template("a..b.%(ext)s"), "a..b.%(ext)s");
    }

    #[test]
    fn accent_rules() {
        assert_eq!(normalize_accent("#A1b2C3").as_deref(), Some("#a1b2c3"));
        assert_eq!(normalize_accent("a1b2c3"), None);
        assert_eq!(normalize_accent("#abc"), None);
        assert_eq!(normalize_accent("#gggggg"), None);
    }

    #[test]
    fn merge_keeps_valid_siblings_of_invalid_field() {
        let d = defaults(Path::new("/v"), Path::new("/a"));
        let user = serde_json::json!({
            "theme": { "mode": "dark", "density": "nope", "fontScale": 1.1 },
            "concurrency": "many",
            "language": "en"
        });
        let s = merge_settings(&d, user);
        assert_eq!(s.theme.mode, ThemeMode::Dark);
        assert_eq!(s.theme.density, Density::Comfortable);
        assert_eq!(s.theme.font_scale, 1.1);
        assert_eq!(s.concurrency, 3);
        assert_eq!(s.language, Language::En);
        assert_eq!(
            s.limit_rate_mbps, None,
            "absent field defaults to unlimited"
        );
    }

    #[test]
    fn limit_rate_rules() {
        let d = defaults(Path::new("/v"), Path::new("/a"));
        for (raw, want) in [
            (serde_json::json!(5), Some(5)),
            (serde_json::json!(1), Some(1)),
            (serde_json::json!(1000), Some(1000)),
            (serde_json::json!(0), None),
            (serde_json::json!(1001), None),
            (serde_json::json!(-3), None),
            (serde_json::json!("fast"), None),
            (serde_json::json!(null), None),
        ] {
            let user = serde_json::json!({ "limitRateMbps": raw, "concurrency": 2 });
            let s = sanitize(merge_settings(&d, user));
            assert_eq!(s.limit_rate_mbps, want, "{raw}");
            assert_eq!(s.concurrency, 2, "siblings survive {raw}");
        }
    }

    #[test]
    fn proxy_rules() {
        for (raw, want) in [
            ("http://127.0.0.1:8080", "http://127.0.0.1:8080"),
            ("  socks5://127.0.0.1:1080  ", "socks5://127.0.0.1:1080"),
            (
                "socks5h://Proxy.Example.com:1080/",
                "socks5h://proxy.example.com:1080",
            ),
            ("HTTPS://proxy.example.com", "https://proxy.example.com"),
            ("socks4://10.0.0.1:1080", "socks4://10.0.0.1:1080"),
            ("socks4a://gw:1080", "socks4a://gw:1080"),
            ("socks5://[::1]:1080", "socks5://[::1]:1080"),
            ("http://[2001:DB8::1]", "http://[2001:db8::1]"),
            ("http://proxy:65535", "http://proxy:65535"),
            ("http://proxy:80", "http://proxy"),
            ("https://proxy:443/", "https://proxy"),
            ("socks5://proxy:80", "socks5://proxy:80"),
            ("http://proxy:", "http://proxy"),
        ] {
            assert_eq!(normalize_proxy(raw).as_deref(), Some(want), "{raw}");
        }
        for bad in [
            "",
            "   ",
            "-x",
            "--proxy",
            "127.0.0.1:8080",
            "proxy.example.com",
            "http://u:p@host:8080",
            "http://user@host:8080",
            "socks5://:secret@host:1080",
            "http://host:8080/path?q",
            "http://host:8080/path",
            "http://host:8080?q=1",
            "http://host:8080#frag",
            "ftp://h",
            "file:///etc/passwd",
            "socks://h:1080",
            "http://host:8080\n--exec=calc",
            "http://ho\r\nst:8080",
            "http://host:8080\r\nX-Injected: 1",
            "http://ho st:8080",
            "http://ho\tst:8080",
            "http://host\u{0}:1",
            "http://host:0",
            "http://host:70000",
            "http://",
            "socks5://",
            "http://ho_st:1",
            "http://-host:1",
            "http://ñandú.com",
            "http://ho%73t:1",
            "http:\\\\host",
            "http://host:123456",
            "http://host:8a",
            "http://[1.2.3.4]",
            "http://[::1",
            "http://a:b:c",
        ] {
            assert_eq!(normalize_proxy(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn network_rules() {
        let d = defaults(Path::new("/v"), Path::new("/a"));
        assert_eq!(d.network, NetworkSettings::default());
        let user = serde_json::json!({
            "network": {
                "proxy": " http://u:p@host:8080 ",
                "ipVersion": "v4",
                "socketTimeoutS": 30,
                "retries": 10
            }
        });
        let s = sanitize(merge_settings(&d, user));
        assert_eq!(s.network.proxy, None, "credentials are never stored");
        assert_eq!(s.network.ip_version, crate::model::IpVersion::V4);
        assert_eq!(s.network.socket_timeout_s, Some(30));
        assert_eq!(s.network.retries, Some(10));

        for (t, want) in [(0, None), (1, Some(1)), (300, Some(300)), (301, None)] {
            let n = sanitize_network(NetworkSettings {
                socket_timeout_s: Some(t),
                ..NetworkSettings::default()
            });
            assert_eq!(n.socket_timeout_s, want, "{t}");
        }
        for (r, want) in [(0, Some(0)), (50, Some(50)), (51, None)] {
            let n = sanitize_network(NetworkSettings {
                retries: Some(r),
                ..NetworkSettings::default()
            });
            assert_eq!(n.retries, want, "{r}");
        }

        // A bad field keeps its siblings; an unknown IP version falls back to auto.
        let user = serde_json::json!({
            "network": { "proxy": "socks5h://gw:1080", "ipVersion": "v5", "retries": "x" },
            "concurrency": 2
        });
        let s = sanitize(merge_settings(&d, user));
        assert_eq!(s.network.proxy.as_deref(), Some("socks5h://gw:1080"));
        assert_eq!(s.network.ip_version, crate::model::IpVersion::Auto);
        assert_eq!(s.network.retries, None);
        assert_eq!(s.concurrency, 2);
    }

    /// A settings file from before the network section loads with every network default.
    #[test]
    fn old_file_without_network_loads() {
        let d = defaults(Path::new("/v"), Path::new("/a"));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut old = serde_json::to_value(&d).unwrap();
        old.as_object_mut().unwrap().remove("network");
        old["limitRateMbps"] = serde_json::json!(5);
        std::fs::write(&file, old.to_string()).unwrap();
        let s = load(&file, d);
        assert_eq!(s.network, NetworkSettings::default());
        assert_eq!(s.limit_rate_mbps, Some(5));
        let direct: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(direct.network, NetworkSettings::default());
    }
}
