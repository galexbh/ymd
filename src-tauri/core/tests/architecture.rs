//! The shape of the code: which module may use which. It reads the sources, so that breaking the
//! order fails here, with the line to look at, and not a year later.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// From the base up. A module uses those of its own layer and of the ones below it.
const LAYERS: [&[&str]; 7] = [
    &["model", "open_url", "paths", "process", "timers", "tmp"],
    &["diagnostics", "settings"],
    &["deps", "ytdlp"],
    &["addon", "auth", "history"],
    &["jobs", "separate", "telegram", "transcribe"],
    &["app"],
    // The window. The only one that knows Tauri.
    &["commands", "lib", "main", "shell", "tray"],
];
const WINDOW: usize = LAYERS.len() - 1;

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

/// The text that is part of ymd, line by line: without comments nor the tests, which go last in a
/// file.
fn code(text: &str) -> String {
    let lines = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""));
    let lines = lines.take_while(|line| !line.starts_with("#[cfg(test)]"));
    lines.flat_map(|line| [line, "\n"]).collect()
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
        let used = uses.entry(module.clone()).or_default();
        let code = code(&std::fs::read_to_string(&file).unwrap());
        for (n, other) in named(&code).into_iter().filter(|(_, o)| *o != module) {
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

#[test]
fn only_the_window_knows_tauri() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    for file in files {
        let inside = file.strip_prefix(&src).unwrap();
        let first = inside.iter().next().unwrap().to_string_lossy();
        if layer(first.trim_end_matches(".rs")) == WINDOW {
            continue;
        }
        let code = code(&std::fs::read_to_string(&file).unwrap());
        for (n, line) in code.lines().enumerate() {
            let place = format!("{}:{}", inside.display(), n + 1);
            assert!(!line.contains("tauri"), "{place}: {line}");
        }
    }
}

#[test]
fn it_reads_what_the_code_uses() {
    let text = "use crate::model::{Job, JobId}; // crate::history\n\
                use crate::{\n    jobs,\n    settings::{self, load},\n    timers,\n};\n\
                fn a() { crate::paths::a(crate::process::b(), super::c()) }\n\
                #[cfg(test)]\nmod tests { use crate::tray; }\n";
    let code = code(text);
    let expected = [
        (1, "model"),
        (2, "jobs"),
        (2, "settings"),
        (2, "timers"),
        (7, "paths"),
        (7, "process"),
    ];
    assert_eq!(named(&code), expected);
}
