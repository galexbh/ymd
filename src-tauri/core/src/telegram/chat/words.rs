//! What the bot says, in the language of ymd. It speaks like the window: the same names, and the
//! same reasons when something fails. Never a path, an account or a setting.

use super::errands::What;
use crate::model::{
    ErrorCode, Job, JobStage, MediaKind, Preset, SeparationJob, SeparationStage, TelegramSend,
    TelegramSendStage, TranscriptJob, TranscriptStage,
};

/// Characters of a title.
const TITLE_CHARS: usize = 256;

#[derive(Clone, Copy)]
pub struct Words {
    pub english: bool,
}

/// Why the captions of a video go in a file of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apart {
    Long,
    Large,
    Failed,
}

impl Words {
    fn pick<'a>(self, spanish: &'a str, english: &'a str) -> &'a str {
        if self.english {
            english
        } else {
            spanish
        }
    }

    pub fn linked(self) -> &'static str {
        self.pick(
            "Listo: esta cuenta quedó vinculada con ymd. Mándame un enlace y te devuelvo el \
             archivo, con botones para pedirlo en otro formato.",
            "Done: this account is linked with ymd. Send me a link and I will send you the file, \
             with buttons to ask for it in another format.",
        )
    }

    pub fn help(self) -> &'static str {
        self.pick(
            "Mándame el enlace de un video o una canción y te devuelvo el archivo, con botones \
             para pedirlo en otro formato.",
            "Send me the link of a video or a song and I will send you the file, with buttons to \
             ask for it in another format.",
        )
    }

    pub fn too_many(self, most: usize) -> String {
        match self.english {
            true => format!("There are {most} unfinished requests. Send it again when one ends."),
            false => format!("Ya hay {most} pedidos sin terminar. Mándalo cuando termine alguno."),
        }
    }

    /// What the profile of the bot says, and its empty chat.
    pub fn about(self) -> (&'static str, &'static str) {
        match self.english {
            true => (
                "Downloads with ymd, on your computer.",
                "Send me the link of a video or a song. ymd downloads it on your computer and the \
                 file arrives here.",
            ),
            false => (
                "Descargas con ymd, en tu computadora.",
                "Mándame el enlace de un video o una canción. ymd lo descarga en tu computadora y \
                 el archivo llega aquí.",
            ),
        }
    }

    pub fn video(self) -> &'static str {
        "Video"
    }

    pub fn music(self) -> &'static str {
        self.pick("Música", "Music")
    }

    /// The button of what is made from a file.
    pub fn more(self) -> &'static str {
        self.pick("Otros formatos", "Other formats")
    }

    pub fn voiceless(self) -> &'static str {
        self.pick("Sin voz", "No voice")
    }

    pub fn text(self, kind: MediaKind) -> &'static str {
        match kind {
            MediaKind::Audio => self.pick("Letra", "Lyrics"),
            MediaKind::Video => self.pick("Subtítulos", "Captions"),
        }
    }

    pub fn translate(self) -> &'static str {
        self.pick("Traducir", "Translate")
    }

    /// What is being made, in its message.
    pub fn made(self, what: What, kind: MediaKind) -> &'static str {
        match what {
            What::Voiceless => self.voiceless(),
            What::Text => self.text(kind),
            What::Translation => self.pick("Traducción", "Translation"),
        }
    }

    pub fn back(self) -> &'static str {
        self.pick("‹ Volver", "‹ Back")
    }

    /// The button that makes a format the usual one.
    pub fn always(self) -> &'static str {
        self.pick("Pedir siempre así", "Always ask for this")
    }

    /// The button of a quality. What it takes is not always known.
    pub fn quality(self, height: u32, size: Option<u64>) -> String {
        match size {
            Some(size) => format!("{height}p · {}", Self::megabytes(size)),
            None => format!("{height}p"),
        }
    }

    pub fn looking(self) -> &'static str {
        self.pick("Buscando las calidades…", "Looking for the qualities…")
    }

    pub fn no_qualities(self) -> &'static str {
        self.pick(
            "El sitio no tiene calidades de video para elegir.",
            "The site has no video qualities to choose from.",
        )
    }

    pub fn none_fits(self, limit: u64) -> String {
        let limit = Self::limit(limit);
        match self.english {
            true => format!("No quality fits: a bot can send up to {limit}."),
            false => format!("Ninguna calidad cabe: un bot puede enviar hasta {limit}."),
        }
    }

    pub fn here(self) -> &'static str {
        self.pick(
            "Ese es el que ya tienes aquí.",
            "That is the one you already have here.",
        )
    }

    pub fn at_it(self) -> &'static str {
        self.pick("Ya está en camino.", "It is on its way already.")
    }

    /// There is nothing left of the file of a button.
    pub fn again(self) -> &'static str {
        self.pick("Mándame el enlace otra vez.", "Send me the link again.")
    }

    pub fn format_chosen(self, name: &str) -> String {
        match self.english {
            true => format!("Done: what you ask for will arrive as {name}."),
            false => format!("Listo: lo que pidas llegará en {name}."),
        }
    }

    /// The built-in ones have a name in each language, as in the window.
    pub fn preset(self, preset: &Preset) -> &str {
        match preset.id.as_str() {
            "best" => self.pick("Mejor calidad", "Best quality"),
            "mp3-320" => "MP3 320 kbps",
            "audio-original" => self.pick("Audio original", "Original audio"),
            _ => &preset.name,
        }
    }

    pub fn cancel(self) -> &'static str {
        self.pick("Cancelar", "Cancel")
    }

    /// A button that is no longer of use.
    pub fn over(self) -> &'static str {
        self.pick("Eso ya terminó.", "That is over already.")
    }

    /// What tells a download from the others.
    pub fn number(self, seq: u64) -> String {
        format!("{} {seq:06}", self.pick("N.º", "No."))
    }

    fn percent(self, share: f64) -> String {
        let percent = (share.clamp(0.0, 1.0) * 100.0).floor();
        match self.english {
            true => format!("{percent}%"),
            // With a space that does not break the line.
            false => format!("{percent}\u{a0}%"),
        }
    }

    fn megabytes(bytes: u64) -> String {
        format!("{}\u{a0}MB", bytes.div_ceil(1_000_000))
    }

    /// The most a bot can send.
    fn limit(bytes: u64) -> String {
        match bytes / 1_000_000 {
            gigas @ 1000.. => format!("{}\u{a0}GB", gigas / 1000),
            megas => format!("{megas}\u{a0}MB"),
        }
    }

    /// The title, if it is known, and below it which one it is and how it goes.
    pub fn card(self, title: Option<&str>, which: &str, state: &str) -> String {
        self.under(title, &format!("{which} · {state}"))
    }

    /// The title, if it is known, and below it what there is to say.
    pub fn under(self, title: Option<&str>, text: &str) -> String {
        let title = title.map(one_line).filter(|t| !t.is_empty());
        title.map_or_else(|| text.to_owned(), |title| format!("{title}\n{text}"))
    }

    pub fn waiting(self) -> &'static str {
        self.pick("En cola", "Queued")
    }

    /// How a download goes. Nothing once it ended.
    pub fn downloading(self, job: &Job) -> Option<String> {
        Some(match job.stage {
            JobStage::Queued => self.waiting().into(),
            JobStage::Downloading => {
                let word = self.pick("Descargando", "Downloading");
                format!("{word} {}", self.percent(job.progress))
            }
            JobStage::Merging => self.pick("Uniendo", "Merging").into(),
            JobStage::Postprocessing => self.pick("Procesando", "Processing").into(),
            JobStage::Paused => self.pick("En pausa", "Paused").into(),
            JobStage::Done | JobStage::Error | JobStage::Canceled => return None,
        })
    }

    fn preparing_audio(self) -> String {
        self.pick("Preparando el audio", "Preparing the audio")
            .into()
    }

    /// There is a file with that name, and ymd asks in its window whether to replace it.
    fn in_the_way(self) -> String {
        self.pick(
            "Ya hay un archivo con ese nombre. Contesta en ymd si lo reemplaza.",
            "A file with that name already exists. Answer in ymd whether to replace it.",
        )
        .into()
    }

    fn at(self, word: &str, share: Option<f64>) -> String {
        match share {
            Some(share) => format!("{word} {}", self.percent(share)),
            None => word.into(),
        }
    }

    /// How a separation goes. Nothing once it ended.
    pub fn separating(self, job: &SeparationJob) -> Option<String> {
        Some(match job.stage {
            SeparationStage::Queued => self
                .pick("En cola para separar", "Queued to separate")
                .into(),
            SeparationStage::Audio => self.preparing_audio(),
            SeparationStage::Separating => {
                self.at(self.pick("Separando", "Separating"), job.progress)
            }
            SeparationStage::Saving => self.pick("Guardando", "Saving").into(),
            SeparationStage::Conflict => self.in_the_way(),
            SeparationStage::Done | SeparationStage::Error | SeparationStage::Canceled => {
                return None
            }
        })
    }

    /// How a transcript goes, or a translation. Nothing once it ended.
    pub fn writing(self, job: &TranscriptJob) -> Option<String> {
        Some(match job.stage {
            TranscriptStage::Queued => self
                .pick("En cola para transcribir", "Waiting to transcribe")
                .into(),
            TranscriptStage::Captions => self
                .pick("Buscando subtítulos", "Looking for captions")
                .into(),
            TranscriptStage::Audio => self.preparing_audio(),
            TranscriptStage::Transcribing => {
                self.at(self.pick("Transcribiendo", "Transcribing"), job.progress)
            }
            TranscriptStage::Translating => {
                self.at(self.pick("Traduciendo", "Translating"), job.progress)
            }
            TranscriptStage::Saving => self.pick("Guardando el texto", "Saving the text").into(),
            TranscriptStage::Burning => self.at(self.burning(), job.progress),
            TranscriptStage::Conflict => self.in_the_way(),
            TranscriptStage::Done | TranscriptStage::Error | TranscriptStage::Canceled => {
                return None
            }
        })
    }

    /// The captions, on their way to the picture.
    pub fn putting_in(self, share: f64) -> String {
        self.at(self.burning(), Some(share))
    }

    fn burning(self) -> &'static str {
        self.pick("Poniendo los subtítulos", "Adding the captions")
    }

    /// The captions came in a file of their own.
    pub fn apart(self, why: Apart) -> &'static str {
        match why {
            Apart::Long => self.pick(
                "El video dura más de 2 horas, así que van aparte, en un archivo .srt.",
                "The video is longer than 2 hours, so they come separately, in an .srt file.",
            ),
            Apart::Large => self.pick(
                "El video no cabe ni en 480p, así que van aparte, en un archivo .srt.",
                "The video doesn’t fit even in 480p, so they come separately, in an .srt file.",
            ),
            Apart::Failed => self.pick(
                "No se pudieron poner en el video, así que van aparte, en un archivo .srt.",
                "Couldn’t add them to the video, so they come separately, in an .srt file.",
            ),
        }
    }

    pub fn preparing(self) -> &'static str {
        self.pick("Preparando el envío", "Preparing to send")
    }

    /// How a file goes. Nothing once it ended.
    pub fn sending(self, send: &TelegramSend) -> Option<String> {
        Some(match send.stage {
            TelegramSendStage::Queued => self.pick("En cola para enviar", "Queued to send").into(),
            TelegramSendStage::Preparing => self.preparing().into(),
            TelegramSendStage::Sending => {
                let word = self.pick("Enviando", "Sending");
                format!("{word} {}", self.percent(send.progress.unwrap_or(0.0)))
            }
            TelegramSendStage::Waiting => self
                .pick(
                    "Esperando para reintentar el envío",
                    "Waiting to try sending again",
                )
                .into(),
            TelegramSendStage::Done | TelegramSendStage::Error | TelegramSendStage::Canceled => {
                return None
            }
        })
    }

    /// In the place of the message, when it cannot be deleted.
    pub fn sent(self) -> &'static str {
        self.pick("Enviado", "Sent")
    }

    pub fn canceled(self) -> &'static str {
        self.pick("Anulado", "Canceled")
    }

    pub fn not_sent(self) -> &'static str {
        self.pick(
            "Envío anulado. El archivo está en tu PC.",
            "Sending canceled. The file is on your PC.",
        )
    }

    /// It was half way when ymd closed, and there is nothing left of it.
    pub fn lost(self) -> &'static str {
        self.pick(
            "Se quedó a medias. Mándame el enlace otra vez.",
            "It was left unfinished. Send me the link again.",
        )
    }

    /// There is a file, and no entry of the catalog to send it by.
    pub fn unfiled(self) -> &'static str {
        self.pick(
            "Se descargó, pero el Catálogo no pudo guardarlo. El archivo está en tu PC.",
            "It was downloaded, but the Catalog could not save it. The file is on your PC.",
        )
    }

    /// yt-dlp found nothing at the link, and does not call it a failure: an empty list.
    pub fn nothing(self) -> &'static str {
        self.pick(
            "Ese enlace no tiene nada que descargar.",
            "There is nothing to download at that link.",
        )
    }

    /// yt-dlp's archive says it was downloaded, and it is not there any more.
    pub fn skipped(self) -> &'static str {
        self.pick(
            "Ya lo habías descargado, y no está en el Catálogo.",
            "You had downloaded it already, and it is not in the Catalog.",
        )
    }

    pub fn failed(self, why: ErrorCode) -> String {
        let word = self.pick("Fallido", "Failed");
        let failed = format!("{word}\n{}", self.reason(why));
        match why {
            // The chat installs nothing.
            ErrorCode::SeparatorMissing
            | ErrorCode::TranscriberMissing
            | ErrorCode::TranslatorMissing => {
                let how = self.pick(
                    "Instálalo en tu PC, en Add-ons.",
                    "Install it on your PC, in Add-ons.",
                );
                format!("{failed}. {how}")
            }
            _ => failed,
        }
    }

    /// The file is downloaded, and could not be sent.
    pub fn stays(self, why: ErrorCode) -> String {
        let here = self.pick("El archivo está en tu PC.", "The file is on your PC.");
        format!("{}. {here}", self.reason(why))
    }

    /// A video that a bot cannot send.
    pub fn too_large(self, size: u64, limit: u64, seq: u64) -> String {
        let (size, limit) = (Self::megabytes(size), Self::limit(limit));
        let number = self.number(seq);
        match self.english {
            true => format!(
                "It takes {size}, and a bot can send up to {limit}. It stayed on your PC, \
                 with the {number}."
            ),
            false => format!(
                "Pesa {size} y un bot puede enviar hasta {limit}. Se quedó en tu PC, con \
                 el {number}."
            ),
        }
    }

    /// The button for a quality that fits.
    pub fn smaller(self, height: u32, size: u64) -> String {
        let size = Self::megabytes(size);
        match self.english {
            true => format!("Send it in {height}p, about {size}"),
            false => format!("Enviarlo en {height}p, unos {size}"),
        }
    }

    /// The same words the window has for it.
    pub fn reason(self, why: ErrorCode) -> &'static str {
        use ErrorCode as E;
        let (spanish, english) = match why {
            E::BotCheck => (
                "YouTube pide confirmar que no eres un bot",
                "YouTube wants to confirm you're not a bot",
            ),
            E::RateLimited => (
                "El sitio limitó tu conexión",
                "The site limited your connection",
            ),
            E::AgeRestricted => ("Video con restricción de edad", "Age-restricted video"),
            E::LoginRequired => (
                "Este contenido requiere iniciar sesión",
                "This content requires signing in",
            ),
            E::Private => ("El video es privado", "The video is private"),
            E::Unavailable => (
                "El video ya no está disponible",
                "The video is no longer available",
            ),
            E::Geoblocked => ("No disponible en tu país", "Not available in your country"),
            E::FfmpegMissing => ("Falta ffmpeg", "ffmpeg is missing"),
            E::JsRuntimeMissing => (
                "Falta el entorno JavaScript (Node.js)",
                "The JavaScript runtime (Node.js) is missing",
            ),
            E::UnsupportedUrl => ("Este enlace no es compatible", "This link isn't supported"),
            E::Network => ("Se perdió la conexión", "The connection dropped"),
            E::CookiesLocked => (
                "El navegador tiene bloqueadas sus cookies",
                "The browser is locking its cookies",
            ),
            E::CookiesDecrypt => (
                "No se pudieron leer las cookies del navegador",
                "Couldn't read the browser's cookies",
            ),
            E::DiskFull => ("No queda espacio en el disco", "The disk is full"),
            E::PermissionDenied => (
                "No hay permiso para escribir en la carpeta",
                "No permission to write to the folder",
            ),
            E::BinaryMissing => (
                "Falta una herramienta necesaria",
                "A required tool is missing",
            ),
            E::FileChanged => (
                "El archivo cambió o ya no está",
                "The file changed or is gone",
            ),
            E::FolderNotWritable => (
                "No se puede guardar en la carpeta del archivo",
                "The file’s folder can’t be written to",
            ),
            E::InCatalog => (
                "El resultado reemplazaría un archivo del catálogo",
                "The result would replace a file in the catalog",
            ),
            E::TelegramTooLarge => (
                "El archivo es muy grande para tu bot",
                "The file is too large for your bot",
            ),
            E::TelegramUnreachable => (
                "No se pudo conectar con Telegram",
                "Couldn’t connect to Telegram",
            ),
            E::TelegramFailed
            | E::TelegramKey
            | E::TelegramBusy
            | E::TelegramBlocked
            | E::TelegramApi => ("Algo falló con Telegram", "Something failed with Telegram"),
            E::SeparatorMissing => ("Falta el Separador", "The Separator is missing"),
            E::SeparateFailed => ("No se pudo separar la voz", "Couldn’t separate the voice"),
            E::NoAudio => ("El archivo no tiene sonido", "The file has no sound"),
            E::NoCaptions => (
                "El sitio no tiene subtítulos que sirvan",
                "The site has no captions that can be used",
            ),
            E::TranscriberMissing => ("Falta el Transcriptor", "The Transcriber is missing"),
            E::TranscribeFailed => ("No se pudo transcribir", "Couldn’t transcribe the file"),
            E::NoSpeech => (
                "No se encontró voz en el archivo",
                "No speech was found in the file",
            ),
            E::LanguageUnsupported => (
                "El Transcriptor no entiende ese idioma",
                "The Transcriber doesn’t understand that language",
            ),
            E::TranslatorMissing => ("Falta el Traductor", "The Translator is missing"),
            E::TranslateFailed => ("No se pudo traducir", "Couldn’t translate the text"),
            E::SameLanguage => (
                "El texto ya está en ese idioma",
                "The text is already in that language",
            ),
            E::VideoFailed => (
                "No se pudo hacer el video con los subtítulos",
                "Couldn’t make the video with its captions",
            ),
            _ => (
                "La descarga falló por un motivo inesperado",
                "The download failed for an unexpected reason",
            ),
        };
        self.pick(spanish, english)
    }
}

/// A title is what a site says: here it takes one line, and not a long one.
fn one_line(title: &str) -> String {
    // The ones that end a line, and the ones that turn around the text after them.
    let breaks = |c| matches!(c, '\u{2028}' | '\u{2029}');
    let turns = |c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let clean = title.replace(|c: char| c.is_control() || breaks(c), " ");
    let clean = clean.replace(turns, "");
    clean.trim().chars().take(TITLE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn a_title_cannot_play_with_the_text() {
        let odd = "Una\nlínea\u{2028}y \u{202e}al revés\u{2069}\t";
        assert_eq!(one_line(odd), "Una línea y al revés");
    }

    const BOTH: [Words; 2] = [Words { english: false }, Words { english: true }];

    fn window(words: Words) -> Value {
        let file = if words.english { "en" } else { "es" };
        let file = format!("{}/../../src/i18n/{file}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    /// The person reads the same in the chat and in the window.
    #[test]
    fn it_says_what_the_window_says() {
        for words in BOTH {
            let window = window(words);
            for code in [
                ErrorCode::BotCheck,
                ErrorCode::RateLimited,
                ErrorCode::AgeRestricted,
                ErrorCode::LoginRequired,
                ErrorCode::Private,
                ErrorCode::Unavailable,
                ErrorCode::Geoblocked,
                ErrorCode::FfmpegMissing,
                ErrorCode::JsRuntimeMissing,
                ErrorCode::UnsupportedUrl,
                ErrorCode::Network,
                ErrorCode::CookiesLocked,
                ErrorCode::CookiesDecrypt,
                ErrorCode::DiskFull,
                ErrorCode::PermissionDenied,
                ErrorCode::BinaryMissing,
                ErrorCode::FileChanged,
                ErrorCode::FolderNotWritable,
                ErrorCode::InCatalog,
                ErrorCode::TelegramTooLarge,
                ErrorCode::TelegramUnreachable,
                ErrorCode::TelegramFailed,
                ErrorCode::SeparatorMissing,
                ErrorCode::SeparateFailed,
                ErrorCode::NoAudio,
                ErrorCode::NoCaptions,
                ErrorCode::TranscriberMissing,
                ErrorCode::TranscribeFailed,
                ErrorCode::NoSpeech,
                ErrorCode::LanguageUnsupported,
                ErrorCode::TranslatorMissing,
                ErrorCode::TranslateFailed,
                ErrorCode::SameLanguage,
                ErrorCode::VideoFailed,
                ErrorCode::Unknown,
            ] {
                let name = serde_json::to_value(code).unwrap();
                let title = &window["error"][name.as_str().unwrap()]["title"];
                assert_eq!(title, words.reason(code));
            }
            let stage = &window["stage"];
            assert_eq!(stage["queued"], words.waiting());
            assert_eq!(stage["canceled"], words.canceled());
            assert_eq!(window["ledger"]["col"]["seq"], words.pick("N.º", "No."));
            assert_eq!(window["transcript"]["translate"], words.translate());
            let its = |name: &str| window[name]["stage"].as_object().unwrap().clone();
            for (stage, name) in its("separate") {
                assert_eq!(name, separation(words, stage));
            }
            for (stage, name) in its("transcript") {
                assert_eq!(name, transcript(words, stage));
            }
            for preset in crate::settings::builtin_presets() {
                let name = &window["presets"]["builtin"][&preset.id];
                assert_eq!(name, words.preset(&preset), "{}", preset.id);
            }
        }
    }

    fn separation(words: Words, stage: String) -> String {
        let job = serde_json::json!({
            "runId": crate::model::JobId::new_v4(), "itemId": 1, "title": "", "outputs": [],
            "quality": "fast", "stage": stage, "progress": null, "eta": null, "missing": null,
            "conflicts": [], "error": null,
        });
        let job = serde_json::from_value(job).unwrap();
        words.separating(&job).unwrap()
    }

    fn transcript(words: Words, stage: String) -> String {
        let job = serde_json::json!({
            "runId": crate::model::JobId::new_v4(), "itemId": 1, "title": "", "stage": stage,
            "progress": null, "source": null, "skipped": null, "language": null,
            "translateTo": null, "video": false, "onlyVideo": false, "missing": null, "conflicts": [], "error": null,
        });
        let job = serde_json::from_value(job).unwrap();
        words.writing(&job).unwrap()
    }

    #[test]
    fn what_is_missing_is_installed_on_the_pc() {
        let [spanish, english] = BOTH;
        assert_eq!(
            spanish.failed(ErrorCode::SeparatorMissing),
            "Fallido\nFalta el Separador. Instálalo en tu PC, en Add-ons."
        );
        assert_eq!(
            english.failed(ErrorCode::TranslatorMissing),
            "Failed\nThe Translator is missing. Install it on your PC, in Add-ons."
        );
    }

    #[test]
    fn a_title_takes_one_line() {
        let [words, _] = BOTH;
        let title = format!("Una\ncon\u{7}saltos {}", "á".repeat(500));
        let card = words.card(Some(&title), &words.number(26), "En cola");
        let (first, second) = card.split_once('\n').unwrap();
        assert!(first.starts_with("Una con saltos ááá"), "{first}");
        assert_eq!(first.chars().count(), TITLE_CHARS);
        assert_eq!(second, "N.º 000026 · En cola");
        assert_eq!(
            words.card(Some(" \n"), &words.number(26), "En cola"),
            "N.º 000026 · En cola"
        );
    }

    #[test]
    fn what_does_not_fit_says_how_large_it_is() {
        let [spanish, english] = BOTH;
        assert_eq!(
            spanish.too_large(213_400_000, 50_000_000, 27),
            "Pesa 214\u{a0}MB y un bot puede enviar hasta 50\u{a0}MB. Se quedó en tu PC, con el \
             N.º 000027."
        );
        assert_eq!(
            english.too_large(2_100_000_000, 2_000_000_000, 27),
            "It takes 2100\u{a0}MB, and a bot can send up to 2\u{a0}GB. It stayed on your PC, with \
             the No. 000027."
        );
        assert_eq!(
            english.smaller(480, 30_100_000),
            "Send it in 480p, about 31\u{a0}MB"
        );
        assert_eq!(
            spanish.quality(1080, Some(95_400_000)),
            "1080p · 96\u{a0}MB"
        );
        assert_eq!(spanish.quality(406, None), "406p");
        assert_eq!(
            spanish.none_fits(50_000_000),
            "Ninguna calidad cabe: un bot puede enviar hasta 50\u{a0}MB."
        );
    }
}
