//! Where the browser brings the answer of Cloudflare: an address of this computer that nobody else
//! can reach, open for that answer and no more.
//!
//! Any page that is open in the browser can knock on it too, so an answer is only taken if the
//! browser went there itself, to the address ymd gave, with the number that only Cloudflare was
//! told. Whoever brings anything else is sent away, and the wait goes on: guessing does not end it.

use super::api::Failure;
use futures_util::stream::{FuturesUnordered, StreamExt};
use sha2::{Digest, Sha256};
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::form_urlencoded;

const PATH: &str = "/cloudflare";
/// The most it reads of who comes.
const HEAD_MAX: usize = 8 * 1024;
/// How long one may take to say what they bring. A browser also opens connections that it may
/// never use.
const PATIENCE: Duration = Duration::from_secs(10);
/// How many it hears at once.
const VISITS_MAX: usize = 16;
/// Characters of what Cloudflare says when it gives no code.
const REASON_CHARS: usize = 100;

pub(super) struct Door {
    listener: TcpListener,
    /// `127.0.0.1:<port>`
    host: String,
    address: String,
    state: String,
    english: bool,
}

/// What somebody brings.
#[derive(Debug, PartialEq, Eq)]
enum Visit {
    /// The answer: a code, or why there is none.
    Answer(Result<String, Failure>),
    /// Anything else, with the status it gets.
    Stranger(u16),
}

impl Door {
    /// In any port that is free, for this computer only.
    pub async fn open(state: String, english: bool) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let host = listener.local_addr()?.to_string();
        let address = format!("http://{host}{PATH}");
        Ok(Self {
            listener,
            host,
            address,
            state,
            english,
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    /// Waits for the answer, and closes.
    pub async fn answer(self) -> Result<String, Failure> {
        let mut visits = FuturesUnordered::new();
        loop {
            tokio::select! {
                came = self.listener.accept(), if visits.len() < VISITS_MAX => match came {
                    Ok((visitor, _)) => visits.push(self.attend(visitor)),
                    // It left before coming in, or there is no room for more just now.
                    Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                },
                Some(answer) = visits.next(), if !visits.is_empty() => {
                    if let Some(answer) = answer {
                        return answer;
                    }
                }
            }
        }
    }

    /// Hears one, and says something to it. Nothing unless it brings the answer.
    async fn attend(&self, mut visitor: TcpStream) -> Option<Result<String, Failure>> {
        let head = tokio::time::timeout(PATIENCE, head(&mut visitor)).await;
        let visit = match head {
            Ok(Ok(head)) => judge(&head, &self.host, &self.state),
            // Whoever says nothing is told nothing.
            _ => return None,
        };
        let page = match &visit {
            Visit::Answer(answer) => page(200, words(answer.is_ok(), self.english), self.english),
            Visit::Stranger(status) => page(*status, "", self.english),
        };
        let told = async {
            visitor.write_all(page.as_bytes()).await?;
            visitor.shutdown().await?;
            // With something left to read, closing cuts the connection, and what was said may be
            // lost. The answer does not wait for this.
            if matches!(visit, Visit::Stranger(_)) {
                let mut rest = [0; 1024];
                while visitor.read(&mut rest).await? > 0 {}
            }
            std::io::Result::Ok(())
        };
        // The answer is as good if the browser does not wait for the page.
        let _ = tokio::time::timeout(PATIENCE, told).await;
        match visit {
            Visit::Answer(answer) => Some(answer),
            Visit::Stranger(_) => None,
        }
    }
}

/// What a request says before its body. Cut if it is too long, which makes it one of nobody.
async fn head(visitor: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut chunk = [0; 1024];
    while head.len() < HEAD_MAX && !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let room = chunk.len().min(HEAD_MAX - head.len());
        let read = visitor
            .read(chunk.get_mut(..room).unwrap_or_default())
            .await?;
        if read == 0 {
            break;
        }
        head.extend(chunk.iter().take(read));
    }
    Ok(head)
}

fn judge(head: &[u8], host: &str, state: &str) -> Visit {
    let text = std::str::from_utf8(head).ok();
    let Some((head, _)) = text.and_then(|text| text.split_once("\r\n\r\n")) else {
        let too_long = head.len() >= HEAD_MAX;
        return Visit::Stranger(if too_long { 431 } else { 400 });
    };
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some("GET"), Some(target), Some("HTTP/1.1"), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Visit::Stranger(405);
    };
    let headers: Vec<(&str, &str)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim(), value.trim()))
        .collect();
    let all = |name: &str| {
        let its = headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name));
        its.map(|(_, value)| *value).collect::<Vec<_>>()
    };
    // A page can only ask for things from inside, and the browser says so. It also says the name
    // of the place it believes it is in, which could be one that leads here.
    let inside = !all("origin").is_empty()
        || all("sec-fetch-mode").iter().any(|v| *v != "navigate")
        || all("sec-fetch-dest").iter().any(|v| *v != "document");
    if inside || all("host") != [host] {
        return Visit::Stranger(403);
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != PATH {
        return Visit::Stranger(404);
    }
    let said: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    // Said twice, nobody knows which one counts.
    let one = |name: &str| {
        let mut its = said.iter().filter(|(n, _)| n == name).map(|(_, v)| v);
        its.next().filter(|_| its.next().is_none())
    };
    // By their prints: how long it takes says nothing of how much of it is right.
    let same = |said: &String| Sha256::digest(said) == Sha256::digest(state);
    if !one("state").is_some_and(same) {
        return Visit::Stranger(403);
    }
    match (one("code"), one("error")) {
        (Some(code), None) if !code.is_empty() => Visit::Answer(Ok(code.clone())),
        (None, Some(error)) => {
            let plain = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
            let why: String = error.chars().filter(plain).take(REASON_CHARS).collect();
            Visit::Answer(Err(match why.as_str() {
                "access_denied" => Failure::Denied(why),
                // It is ymd that Cloudflare does not want.
                _ => Failure::refused(why),
            }))
        }
        _ => Visit::Stranger(400),
    }
}

fn words(given: bool, english: bool) -> &'static str {
    match (given, english) {
        (true, true) => "Done. You can go back to ymd.",
        (true, false) => "Listo. Ya puedes volver a ymd.",
        (false, true) => "ymd did not get the permission. You can go back to it.",
        (false, false) => "ymd no recibió el permiso. Ya puedes volver a él.",
    }
}

/// A whole answer. The page asks for nothing, and tells nobody where it was.
fn page(status: u16, text: &str, english: bool) -> String {
    let language = if english { "en" } else { "es" };
    let body = match text {
        "" => String::new(),
        text => format!(
            "<!doctype html><html lang=\"{language}\"><meta charset=\"utf-8\"><title>ymd</title>\
             <link rel=\"icon\" href=\"data:,\"><style>:root{{color-scheme:light dark}}\
             body{{font:1.25rem system-ui,sans-serif;margin:20vh auto;max-width:30rem;\
             padding:0 1.5rem;text-align:center}}</style><p>{text}</p></html>"
        ),
    };
    let reason = match status {
        200 => "OK",
        _ => "No",
    };
    format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
         Referrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "127.0.0.1:5000";
    const STATE: &str = "the-number";

    /// What a browser says when it goes to `target`.
    fn going(target: &str) -> String {
        format!(
            "GET {target} HTTP/1.1\r\nHost: {HOST}\r\nSec-Fetch-Mode: navigate\r\n\
             Sec-Fetch-Dest: document\r\nSec-Fetch-Site: cross-site\r\n\r\n"
        )
    }

    fn seen(head: &str) -> Visit {
        judge(head.as_bytes(), HOST, STATE)
    }

    const GOOD: &str = "/cloudflare?code=a%2Bb&state=the-number";

    #[test]
    fn the_answer_is_heard() {
        assert_eq!(seen(&going(GOOD)), Visit::Answer(Ok("a+b".into())));
        // An older browser does not say how it comes.
        let old = format!("GET {GOOD} HTTP/1.1\r\nhost: {HOST}\r\n\r\n");
        assert_eq!(seen(&old), Visit::Answer(Ok("a+b".into())));
        let no = going("/cloudflare?error=access_denied&error_description=x&state=the-number");
        let why = Failure::Denied("access_denied".into());
        assert_eq!(seen(&no), Visit::Answer(Err(why)));
        let no = going("/cloudflare?error=invalid_scope%0A<b>&state=the-number");
        let why = Failure::refused("invalid_scopeb");
        assert_eq!(seen(&no), Visit::Answer(Err(why)));
    }

    #[test]
    fn a_stranger_is_sent_away() {
        let good = going(GOOD);
        for (head, status) in [
            (going("/cloudflare?code=x&state=the-numbe"), 403),
            (going("/cloudflare?code=x"), 403),
            (going("/cloudflare?code=x&state="), 403),
            (going("/cloudflare?error=access_denied&state=other"), 403),
            (
                going("/cloudflare?code=x&state=other&state=the-number"),
                403,
            ),
            (going("/cloudflare?code=x&code=y&state=the-number"), 400),
            (going("/cloudflare?code=&state=the-number"), 400),
            (going("/cloudflare?state=the-number"), 400),
            (going("/cloudflare?code=x&error=y&state=the-number"), 400),
            (going("/?code=x&state=the-number"), 404),
            (going("/cloudflare/?code=x&state=the-number"), 404),
            (going("/favicon.ico"), 404),
            (going(&format!("http://{HOST}{GOOD}")), 404),
            (good.replace("GET", "POST"), 405),
            (good.replace("HTTP/1.1", "HTTP/1.1 x"), 405),
            (good.replace(HOST, "evil.example:5000"), 403),
            (good.replace(HOST, "localhost:5000"), 403),
            (good.replace("Host:", "X-Host:"), 403),
            (good.replace("Host:", "Host: evil.example\r\nHost:"), 403),
            (good.replace("navigate", "no-cors"), 403),
            (good.replace("document", "iframe"), 403),
            (good.replace("Host:", "Origin: null\r\nHost:"), 403),
            (good.replace("\r\n\r\n", ""), 400),
            (String::new(), 400),
            ("a".repeat(HEAD_MAX), 431),
        ] {
            assert_eq!(seen(&head), Visit::Stranger(status), "{head}");
        }
    }

    #[test]
    fn the_page_gives_nothing_away() {
        for (given, english, said) in [
            (true, true, "go back to ymd"),
            (true, false, "volver a ymd"),
            (false, true, "did not get"),
            (false, false, "no recibió"),
        ] {
            let page = page(200, words(given, english), english);
            assert!(page.contains(said), "{page}");
            assert!(page.contains("\r\nReferrer-Policy: no-referrer\r\n"));
            assert!(page.contains("\r\nCache-Control: no-store\r\n"));
            assert!(!page.contains("<script"));
            let (head, body) = page.split_once("\r\n\r\n").unwrap();
            assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        }
    }
}
