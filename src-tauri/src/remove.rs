//! Removing ymd from the computer (`docs/specs/desinstalar.md`): from the window, which hands it over
//! and closes, and the process that does it, which has no window.
//!
//! On Windows it is the uninstaller that asks, and it starts that process (`windows/hooks.nsh`). Where
//! there is none, ymd starts it, and it tells what happens itself.

use crate::{data_dir_from, IDENTIFIER};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tauri::AppHandle;
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons as Buttons, MessageDialogKind as Look, MessageDialogResult,
};
use ymd_core::app::remove_all::{own_tools, Kind, Outcome, Patience, Places, Removal};
use ymd_core::auth::native_registry;
use ymd_core::auth::vault::Vault;
use ymd_core::model::{CmdResult, CommandError, Language};
use ymd_core::paths;

const REMOVE: &str = "--remove-everything";
/// The person said that the keys stay.
const KEEP_KEYS: &str = "--keep-keys";
/// Nobody else is going to say how it went.
const TELL: &str = "--tell";

/// A release is the only one that removes the ymd of a person. One that is being developed is run
/// next to it, in the computer of whoever works on it.
const IS_RELEASE: bool = !cfg!(any(debug_assertions, feature = "test-support"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Asked {
    keep_keys: bool,
    tell: bool,
}

/// What the process was asked for. Only with these arguments and no other: a page, or the browser
/// that starts ymd for the cookies, can choose some of them.
fn asked(args: &[String]) -> Option<Asked> {
    let [first, rest @ ..] = args else {
        return None;
    };
    let known = rest.iter().all(|arg| arg == KEEP_KEYS || arg == TELL);
    let has = |flag: &str| rest.iter().any(|arg| arg == flag);
    (first == REMOVE && known).then(|| Asked {
        keep_keys: has(KEEP_KEYS),
        tell: has(TELL),
    })
}

/// Runs `ymd --remove-everything` and returns its exit code, or `None` for a normal launch.
pub fn maybe_remove_everything() -> Option<i32> {
    let args = crate::arguments();
    let asked = asked(args.get(1..)?)?;
    let outcome = remove(asked.keep_keys);
    eprintln!("{}", report(&outcome));
    let is_clean = matches!(
        outcome,
        Outcome::Done {
            something_stays: false,
            ..
        }
    );
    if asked.tell && !is_clean {
        tell(outcome);
    }
    Some(outcome.code())
}

fn remove(keep_keys: bool) -> Outcome {
    let Some(places) = own_places() else {
        return Outcome::NoFolder;
    };
    let removal = Removal {
        places: &places,
        vault: vault(),
        forget_in_browsers: &|data| {
            if IS_RELEASE {
                native_registry::unregister(data)
            } else {
                Ok(())
            }
        },
        keep_keys,
        patience: Patience::default(),
    };
    removal.run()
}

#[cfg(not(feature = "test-support"))]
fn vault() -> Arc<dyn Vault> {
    Arc::new(ymd_core::auth::vault::SystemVault::default())
}

/// The tests never reach the keychain of who runs them.
#[cfg(feature = "test-support")]
fn vault() -> Arc<dyn Vault> {
    Arc::new(ymd_core::auth::vault::MemoryVault::default())
}

/// Where everything is for the process that removes it. The one of a test only knows the folder that
/// the test gives it.
fn own_places() -> Option<Places> {
    if IS_RELEASE {
        return places(IDENTIFIER, |name| std::env::var_os(name));
    }
    // One that is being developed has the keychain of the person, and nothing to delete.
    let data = crate::test_data_dir().filter(|_| cfg!(feature = "test-support"))?;
    Some(Places {
        config: data.clone(),
        tools: data.join("bin"),
        window: Vec::new(),
        temp: None,
        data,
    })
}

/// Where everything of the program called `identifier` is, from the variables `var` gives.
fn places(identifier: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<Places> {
    let folder = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = data_dir_from(identifier, &var)?;
    let (config, window) = if cfg!(windows) {
        let local = folder("LOCALAPPDATA")?.join(identifier);
        (data.clone(), vec![local.join("EBWebView")])
    } else if cfg!(target_os = "macos") {
        let library = folder("HOME")?.join("Library");
        let window = [
            format!("Caches/{identifier}"),
            format!("HTTPStorages/{identifier}"),
            format!("HTTPStorages/{identifier}.binarycookies"),
            format!("Preferences/{identifier}.plist"),
            format!("Saved Application State/{identifier}.savedState"),
            format!("WebKit/{identifier}"),
        ];
        let mut window: Vec<_> = window.map(|name| library.join(name)).into();
        // The system gives each program a folder in that of temporaries, and another one next to it.
        if let Some(temp) = folder("TMPDIR") {
            let caches = temp.with_file_name("C");
            window.extend([temp, caches].map(|place| place.join(identifier)));
        }
        (data.clone(), window)
    } else {
        let base = |name, usual| folder(name).or_else(|| folder("HOME").map(|h| h.join(usual)));
        let config = base("XDG_CONFIG_HOME", ".config")?.join(identifier);
        // The rest of it is with the data.
        let cache = base("XDG_CACHE_HOME", ".cache")?.join(identifier);
        (config, vec![cache])
    };
    Some(Places {
        tools: own_tools(&data),
        temp: cfg!(windows).then(std::env::temp_dir),
        data,
        config,
        window,
    })
}

/// For the window: where its things are, and whether the system has an uninstaller for it.
pub fn of_window(app: &AppHandle) -> CmdResult<(Places, bool)> {
    let places = places(&app.config().identifier, |name| std::env::var_os(name));
    let places = places.ok_or_else(|| CommandError::unknown(crate::NO_DATA_DIR))?;
    Ok((places, uninstaller().is_some()))
}

/// The one that the installer of Windows left next to ymd.
fn uninstaller() -> Option<PathBuf> {
    let file = std::env::current_exe()
        .ok()?
        .with_file_name("uninstall.exe");
    (cfg!(windows) && file.is_file()).then_some(file)
}

/// Starts who removes ymd. It waits for this one to close.
pub fn hand_over(app: &AppHandle) -> CmdResult<()> {
    if !IS_RELEASE || app.config().identifier != IDENTIFIER {
        return Err(CommandError::unknown(
            "only an installed ymd can be removed",
        ));
    }
    let mut remover = match uninstaller() {
        Some(file) => {
            let mut command = Command::new(file);
            // With its box already checked (`deleteAppData`).
            command.arg("/DELETEAPPDATA");
            command
        }
        None => {
            let program = paths::current_program().map_err(CommandError::unknown)?;
            let mut command = Command::new(program);
            command.args([REMOVE, TELL]);
            command
        }
    };
    // None of them may stop ymd from closing.
    remover.stdin(Stdio::null());
    remover.stdout(Stdio::null()).stderr(Stdio::null());
    // Its folder is going to be deleted.
    remover.current_dir(std::env::temp_dir());
    remover.spawn().map_err(CommandError::unknown)?;
    Ok(())
}

/// What the process writes: kinds of things, and never the name of one.
fn report(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Done {
            keys_stay,
            something_stays,
        } => {
            let keys = if *keys_stay { "; the keys stay" } else { "" };
            let other = "; something that is not known to be of ymd stays";
            let other = if *something_stays { other } else { "" };
            format!("ymd: removed{keys}{other}")
        }
        Outcome::Open => "ymd: it is open, nothing was removed".into(),
        Outcome::Keychain => "ymd: the keychain does not let the keys be removed".into(),
        Outcome::Left(kinds) => format!("ymd: could not remove: {}", names(kinds, true)),
        Outcome::NoFolder => crate::NO_DATA_DIR.into(),
    }
}

fn names(kinds: &[Kind], english: bool) -> String {
    let name = |kind: &Kind| match (kind, english) {
        (Kind::Browsers, true) => "the link with the browsers",
        (Kind::Browsers, false) => "el enlace con los navegadores",
        (Kind::Tools, true) => "the tools and add-ons",
        (Kind::Tools, false) => "las herramientas y los add-ons",
        (Kind::Songs, true) => "the songs and characters",
        (Kind::Songs, false) => "las canciones y los personajes",
        (Kind::Data, true) => "the catalog, the cookies and the settings",
        (Kind::Data, false) => "el catálogo, las cookies y los ajustes",
        (Kind::Installers, true) => "the installers of former updates",
        (Kind::Installers, false) => "los instaladores de otras versiones",
    };
    kinds.iter().map(name).collect::<Vec<_>>().join(", ")
}

/// What can be done about something that did not go well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Again,
    /// Without the keys.
    Skip,
    Leave,
}

/// One question to the person, in their language.
struct Question {
    text: String,
    look: Look,
    /// What each button says and does. The first one is the usual answer.
    answers: Vec<(&'static str, Answer)>,
}

fn question(outcome: &Outcome, english: bool) -> Question {
    let say = |en: &'static str, es: &'static str| if english { en } else { es };
    let again = (say("Retry", "Reintentar"), Answer::Again);
    let close = (say("Close", "Cerrar"), Answer::Leave);
    let (text, look, answers) = match outcome {
        Outcome::Open => (
            say(
                "ymd is still open, and nothing was deleted. Close it and press Retry.",
                "ymd sigue abierto, y no se ha borrado nada. Ciérralo y pulsa Reintentar.",
            )
            .into(),
            Look::Warning,
            vec![again, (say("Cancel", "Cancelar"), Answer::Leave)],
        ),
        Outcome::Keychain => (
            say(
                "The keys that ymd saved in the keychain could not be deleted.\n\n\
                 Retry: tries again.\n\
                 Skip: leaves them and deletes the rest.\n\
                 Cancel: the rest of ymd stays. What was deleted does not come back.",
                "No se pudieron borrar las claves que ymd guardó en el llavero.\n\n\
                 Reintentar: vuelve a probar.\n\
                 Omitir: las deja y borra lo demás.\n\
                 Anular: lo demás de ymd se queda. Lo que ya se borró no vuelve.",
            )
            .into(),
            Look::Warning,
            vec![
                again,
                (say("Skip", "Omitir"), Answer::Skip),
                (say("Cancel", "Anular"), Answer::Leave),
            ],
        ),
        Outcome::Left(kinds) => {
            let kinds = names(kinds, english);
            let text = if english {
                format!("Part of ymd could not be deleted: {kinds}.")
            } else {
                format!("No se pudo borrar todo. Queda algo de: {kinds}.")
            };
            (text, Look::Warning, vec![again, close])
        }
        Outcome::NoFolder => (
            say(
                "ymd cannot tell where its data is, so nothing was deleted.",
                "ymd no sabe dónde están sus datos, así que no se ha borrado nada.",
            )
            .into(),
            Look::Error,
            vec![close],
        ),
        Outcome::Done { .. } => (
            say(
                "ymd was removed. Something may stay that it does not know as its own, such as \
                 your files in its folders, or tools on a drive that is not connected.",
                "ymd se ha quitado. Puede quedar algo que no reconoce como suyo, como archivos \
                 tuyos en sus carpetas, o herramientas en un disco que no está conectado.",
            )
            .into(),
            Look::Info,
            vec![close],
        ),
    };
    Question {
        text,
        look,
        answers,
    }
}

/// Asks, and tries again for as long as the person wants. It ends the process.
fn tell(mut outcome: Outcome) -> ! {
    let english = Language::System.is_english(tauri_plugin_os::locale().as_deref());
    // What the person said of the keys also counts if something else has to be tried again.
    let mut keep_keys = false;
    with_dialogs(Box::new(move |app| loop {
        match ask(app, question(&outcome, english)) {
            Answer::Leave => return outcome.code(),
            Answer::Again => {}
            Answer::Skip => keep_keys = true,
        }
        outcome = remove(keep_keys);
        if matches!(
            outcome,
            Outcome::Done {
                something_stays: false,
                ..
            }
        ) {
            return outcome.code();
        }
    }))
}

fn ask(app: &AppHandle, question: Question) -> Answer {
    let label = |i: usize| {
        let (label, _) = question.answers.get(i)?;
        Some((*label).to_string())
    };
    let buttons = match (label(0), label(1), label(2)) {
        (Some(a), Some(b), Some(c)) => Buttons::YesNoCancelCustom(a, b, c),
        (Some(a), Some(b), None) => Buttons::OkCancelCustom(a, b),
        (Some(a), ..) => Buttons::OkCustom(a),
        (None, ..) => Buttons::Ok,
    };
    let dialog = app.dialog().message(question.text).title("ymd");
    let pressed = dialog.kind(question.look).buttons(buttons);
    let pressed = match pressed.blocking_show_with_result() {
        MessageDialogResult::Custom(label) => label,
        // Closed without an answer.
        _ => return Answer::Leave,
    };
    let mut answers = question.answers.iter();
    answers
        .find(|(label, _)| *label == pressed)
        .map_or(Answer::Leave, |(_, answer)| *answer)
}

/// Another ymd is removing everything: this one says so and does not start.
pub fn tell_it_is_being_removed() -> ! {
    with_dialogs(Box::new(|app| {
        let english = Language::System.is_english(tauri_plugin_os::locale().as_deref());
        let (text, close) = if english {
            ("ymd is being removed from this computer.", "Close")
        } else {
            ("ymd se está quitando de este equipo.", "Cerrar")
        };
        ask(
            app,
            Question {
                text: text.into(),
                look: Look::Info,
                answers: vec![(close, Answer::Leave)],
            },
        );
        1
    }))
}

type Talk = Box<dyn FnOnce(&AppHandle) -> i32 + Send>;

/// Runs `talk` in a ymd without windows, which only has dialogs, and ends with the code it returns.
fn with_dialogs(talk: Talk) -> ! {
    let mut context = crate::context();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let app = app.handle().clone();
            // A dialog needs this thread to be free.
            std::thread::spawn(move || {
                let code = talk(&app);
                app.exit(code);
            });
            Ok(())
        })
        .build(context);
    match app {
        Ok(app) => app.run(|_, _| {}),
        // There is no screen to say it on.
        Err(e) => eprintln!("ymd: {e}"),
    }
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_page_cannot_ask_for_it() {
        for wrong in [
            &[][..],
            &["--open-url", "https://example.com"],
            &["--open-url", REMOVE],
            &["https://example.com", REMOVE],
            &[REMOVE, "https://example.com"],
            &[REMOVE, "--parent-window=0"],
            &[
                "chrome-extension://gicaphbpepkphmeciigjhdpnbcaflfgd/",
                REMOVE,
            ],
            &["--remove-everything=1"],
            &["--Remove-Everything"],
            &[KEEP_KEYS],
            &[TELL, REMOVE],
        ] {
            assert_eq!(asked(&args(wrong)), None, "{wrong:?}");
        }
        let plain = Asked {
            keep_keys: false,
            tell: false,
        };
        assert_eq!(asked(&args(&[REMOVE])), Some(plain));
        let all = Asked {
            keep_keys: true,
            tell: true,
        };
        assert_eq!(asked(&args(&[REMOVE, TELL, KEEP_KEYS])), Some(all));
    }

    fn outcomes() -> Vec<Outcome> {
        let every = [
            Kind::Browsers,
            Kind::Tools,
            Kind::Songs,
            Kind::Data,
            Kind::Installers,
        ];
        vec![
            Outcome::Open,
            Outcome::Keychain,
            Outcome::Left(every.into()),
            Outcome::NoFolder,
            Outcome::Done {
                keys_stay: true,
                something_stays: true,
            },
        ]
    }

    #[test]
    fn it_says_kinds_and_no_names() {
        for outcome in outcomes() {
            let texts = [
                report(&outcome),
                question(&outcome, true).text,
                question(&outcome, false).text,
            ];
            for text in texts {
                let names_one = text.contains(['/', '\\']) || text.contains(IDENTIFIER);
                assert!(!names_one && !text.is_empty(), "{text}");
            }
        }
    }

    #[test]
    fn there_is_always_a_way_out() {
        for outcome in outcomes() {
            for english in [true, false] {
                let answers = question(&outcome, english).answers;
                let ways_out = answers
                    .iter()
                    .filter(|(_, answer)| *answer == Answer::Leave);
                assert_eq!(ways_out.count(), 1, "{outcome:?}");
                let can_skip = answers.iter().any(|(_, answer)| *answer == Answer::Skip);
                // Only the keys can be left on purpose.
                assert_eq!(can_skip, outcome == Outcome::Keychain);
            }
        }
    }

    /// What each answer means for the uninstaller of Windows is written in `windows/hooks.nsh`.
    #[test]
    fn the_uninstaller_knows_every_answer() {
        let hooks = Path::new(env!("CARGO_MANIFEST_DIR")).join("windows/hooks.nsh");
        let hooks = std::fs::read_to_string(hooks).unwrap();
        assert!(hooks.contains(&format!(
            r#"${{MAINBINARYNAME}}.exe" {REMOVE}$YmdKeepKeys'"#
        )));
        assert!(hooks.contains(&format!(r#"StrCpy $YmdKeepKeys " {KEEP_KEYS}""#)));
        let case = |outcome: &Outcome| format!("${{Case}} {} ;", outcome.code());
        let done = |keys_stay, something_stays| Outcome::Done {
            keys_stay,
            something_stays,
        };
        for known in [
            done(false, false),
            done(true, false),
            done(false, true),
            done(true, true),
            Outcome::Open,
            Outcome::Keychain,
        ] {
            assert!(hooks.contains(&case(&known)), "{known:?}");
        }
        // These are asked about like anything that is not known.
        for other in [Outcome::Left(Vec::new()), Outcome::NoFolder] {
            assert!(!hooks.contains(&case(&other)), "{other:?}");
        }
    }

    #[test]
    fn every_place_is_of_ymd() {
        let root = if cfg!(windows) { r"C:\me" } else { "/home/me" };
        // A folder of its own for each variable.
        let var = |name: &str| Some(Path::new(root).join(name).into_os_string());
        let found = places(IDENTIFIER, var).unwrap();
        let named = |path: &Path| path.to_string_lossy().contains(IDENTIFIER);
        assert!(named(&found.data) && named(&found.config));
        assert!(!found.window.is_empty() && found.window.iter().all(|path| named(path)));
        assert!(found.window.iter().all(|path| path.starts_with(root)));
        // A variable that is missing, or that leads nowhere, is no place to delete from.
        assert_eq!(places(IDENTIFIER, |_| None), None);
        assert_eq!(places(IDENTIFIER, |_| Some("relative".into())), None);
    }
}
