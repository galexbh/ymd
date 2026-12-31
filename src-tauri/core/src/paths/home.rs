//! The home folder of whoever uses ymd, which has their name.
//!
//! What they copy to report an error, what is written to the logs and what goes in a diagnostics
//! export say `~` instead: where something was is of use, and whose computer it is, not.

use regex::{Captures, Regex};
use std::sync::LazyLock;

/// `C:\Users\<name>` in any form: `\`, `\\` (JSON) or `/`.
static WINDOWS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let home = r#"(?i)\b[a-z]:(?:\\\\|\\|/)(?:users|documents and settings)(?:\\\\|\\|/)[^\\/"'<>|:*?\r\n]+"#;
    Regex::new(home).ok()
});
/// `/home/<name>`, `/Users/<name>`, `/var/home/<name>`.
static UNIX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let home = r#"(?P<pre>^|[\s"'=(\[:,;])(?:/var)?/(?:home|Users)/[^/\s"'<>\\]+"#;
    Regex::new(home).ok()
});

/// That of this user, for homes outside the usual places (e.g. `/data/ana`).
static THIS: LazyLock<Option<String>> = LazyLock::new(|| {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(var)
        .ok()
        .map(|h| h.trim_end_matches(['/', '\\']).to_string())
        .filter(|h| h.len() > 3)
});

/// The home folder of this user.
pub fn home() -> Option<&'static str> {
    THIS.as_deref()
}

/// `text` with `~` where it has a home folder. The rest stays as it is.
pub fn without_home(text: &str) -> String {
    // It fails closed: without its patterns, nothing is said.
    hide(text, home()).unwrap_or_default()
}

/// [`without_home`] with an explicit home folder. `None` when a pattern is not available.
pub fn hide(text: &str, home: Option<&str>) -> Option<String> {
    let mut text = text.to_owned();
    if let Some(home) = home.filter(|home| !home.is_empty()) {
        text = text.replace(home, "~");
        let escaped = home.replace('\\', "\\\\");
        if escaped != home {
            text = text.replace(&escaped, "~");
        }
    }
    let text = WINDOWS.as_ref()?.replace_all(&text, "~");
    let before = |c: &Captures| format!("{}~", &c["pre"]);
    Some(UNIX.as_ref()?.replace_all(&text, before).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn only_the_home_folder_is_hidden() {
        for (text, shown) in [
            (
                r"create C:\Users\Ana María\AppData\Roaming\ymd\luna-2.png.new: Acceso denegado",
                r"create ~\AppData\Roaming\ymd\luna-2.png.new: Acceso denegado",
            ),
            (
                "open /home/ana/Videos/a.mp4: denied",
                "open ~/Videos/a.mp4: denied",
            ),
            (r"create D:\tools\a", r"create D:\tools\a"),
            // Those of the logs also lose their links. Here they say what failed.
            (
                "could not reach https://example.com/a.png",
                "could not reach https://example.com/a.png",
            ),
        ] {
            assert_eq!(without_home(text), shown);
        }
        let mine = hide("open /data/ana/a", Some("/data/ana"));
        assert_eq!(mine.as_deref(), Some("open ~/a"));
    }
}
