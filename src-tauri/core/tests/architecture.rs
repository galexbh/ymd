//! The shape of the code: which module may use which. It reads the sources, so that breaking the
//! order fails here, with the line to look at, and not a year later.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// From the base up. A module uses those of its own layer and of the ones below it.
const LAYERS: [&[&str]; 6] = [
    &[
        "model", "open_url", "paths", "process", "text", "timers", "tmp",
    ],
    &["diagnostics", "settings"],
    &["deps", "ytdlp"],
    &["addon", "auth", "history"],
    &[
        "jobs",
        "karaoke",
        "rooms",
        "separate",
        "telegram",
        "transcribe",
    ],
    &["app"],
];

fn layer(module: &str) -> usize {
    let found = LAYERS.iter().position(|layer| layer.contains(&module));
    found.unwrap_or_else(|| panic!("`{module}` is in no layer: add it to LAYERS"))
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("tests.rs") {
            found.push(path);
        }
    }
}

/// `line` without its comment. The `//` of an address inside a text does not begin one.
fn without_comment(line: &str) -> &str {
    let mut begins = line.match_indices("//").map(|(at, _)| at);
    let begin = begins.find(|at| line[..*at].matches('"').count().is_multiple_of(2));
    begin.map_or(line, |at| &line[..at])
}

/// The text that is part of ymd, line by line: without comments nor what is only for the tests.
fn code(text: &str) -> String {
    let mut only_tests = false;
    let mut code = String::new();
    for line in text.lines() {
        let line = without_comment(line).trim_end();
        only_tests |= line.starts_with("#[cfg(test)]");
        if !only_tests {
            code.push_str(line);
        }
        code.push('\n');
        // As rustfmt writes it, an item ends in the first line without a margin that ends in one
        // of these.
        let ends = !line.starts_with([' ', '#']) && line.ends_with([';', '}']);
        only_tests &= !ends;
    }
    code
}

/// The modules named after `crate::`, also those of `crate::{a, b::c}`, and their lines.
fn named(code: &str) -> Vec<(usize, &str)> {
    let ident = |text: &'_ str| {
        let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        end.unwrap_or(text.len())
    };
    let mut modules = Vec::new();
    for (at, start) in code.match_indices("crate::") {
        let line = code[..at].lines().count().max(1);
        let rest = &code[at + start.len()..];
        let Some(group) = rest.strip_prefix('{') else {
            modules.push((line, &rest[..ident(rest)]));
            continue;
        };
        // Until its own closing brace.
        let mut depth = 1;
        let end = group.find(|c| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            depth == 0
        });
        let items = group[..end.unwrap_or(group.len())].split(|c| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            c == ',' && depth == 0
        });
        modules.extend(
            items
                .map(|item| (line, item.trim()))
                .map(|(n, i)| (n, &i[..ident(i)])),
        );
    }
    // The rest are types and functions of the root.
    modules.retain(|(_, m)| m.starts_with(|c: char| c.is_ascii_lowercase()));
    modules
}

/// Who uses whom, with one place where it does.
fn uses() -> BTreeMap<String, BTreeMap<String, String>> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    let mut uses: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for file in files {
        let inside = file.strip_prefix(&src).unwrap();
        let first = inside.iter().next().unwrap().to_string_lossy();
        let module = first.trim_end_matches(".rs").to_owned();
        if module == "lib" {
            continue;
        }
        let used = uses.entry(module.clone()).or_default();
        let code = code(&std::fs::read_to_string(&file).unwrap());
        // `super` in a module of the root is the root. Further inside, it is the module.
        let at_root =
            inside.components().count() == 1 || inside == Path::new(&module).join("mod.rs");
        let above = at_root.then(|| code.replace("super::", "crate::"));
        let above = above.iter().flat_map(|code| named(code));
        let above = above.filter(|(_, o)| LAYERS.concat().contains(o));
        let named = named(&code).into_iter().chain(above);
        for (n, other) in named.filter(|(_, o)| *o != module) {
            let place = || format!("{}:{n}", inside.display());
            used.entry(other.to_owned()).or_insert_with(place);
        }
    }
    uses
}

#[test]
fn modules_only_use_the_layers_below() {
    let mut wrong = Vec::new();
    for (module, used) in &uses() {
        for (other, place) in used {
            if layer(other) > layer(module) {
                wrong.push(format!("{module} uses {other} ({place})"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn no_module_ends_up_using_itself() {
    let uses = uses();
    for module in uses.keys() {
        let (mut seen, mut next) = (BTreeSet::new(), vec![(module, module.clone())]);
        while let Some((at, way)) = next.pop() {
            for (other, place) in uses.get(at).into_iter().flatten() {
                let way = format!("{way} → {other} ({place})");
                assert_ne!(other, module, "{way}");
                if seen.insert(other) {
                    next.push((other, way));
                }
            }
        }
    }
}

/// A `pub use` there would let a module reach one above it without naming it.
#[test]
fn the_root_only_lists_the_modules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let root = std::fs::read_to_string(root).unwrap();
    let last_attribute = root.rfind(")]").unwrap();
    for line in root[last_attribute + 2..].lines().filter(|l| !l.is_empty()) {
        assert!(
            line.starts_with("pub mod ") && line.ends_with(';'),
            "{line}"
        );
    }
}

/// The compiler does the rest: what is not in the manifest cannot be used.
#[test]
fn the_core_knows_no_window() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let manifest = std::fs::read_to_string(manifest).unwrap();
    assert!(!manifest.contains("tauri"), "{manifest}");
}

/// FFmpeg guesses what a file is, and a list of other files makes it open them. `addon::media::source`
/// says what a downloaded one may be, and `-f` what one of ymd's own is.
#[test]
fn every_read_says_what_it_takes() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    let mut reads = 0;
    for file in files {
        let code = code(&std::fs::read_to_string(&file).unwrap());
        for (n, line) in code
            .lines()
            .enumerate()
            .filter(|(_, l)| l.contains("\"-i\""))
        {
            let says = line.contains("\"-f\", ") || line.contains("FORMATS, \"-i\"");
            assert!(says, "{}:{}: {line}", file.display(), n + 1);
            reads += 1;
        }
    }
    assert!(reads > 0, "the arguments are written in another way now");
}

#[test]
fn it_reads_what_the_code_uses() {
    let text = "use crate::model::{Job, JobId}; // crate::history\n\
                use crate::{\n    jobs,\n    settings::{self, load},\n    timers,\n};\n\
                fn a() { crate::paths::a(crate::process::b(), super::c()) }\n\
                #[cfg(test)]\nconst A: &str = \"https://a\"; // crate::history\n\
                #[cfg(test)]\nmod tests {\n    use crate::app;\n    fn a() {}\n}\n\
                use crate::auth;\n";
    let code = code(text);
    let expected = [
        (1, "model"),
        (2, "jobs"),
        (2, "settings"),
        (2, "timers"),
        (7, "paths"),
        (7, "process"),
        (15, "auth"),
    ];
    assert_eq!(named(&code), expected);
}
