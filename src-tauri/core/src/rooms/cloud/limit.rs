//! The daily limit of the free plan of Cloudflare, told apart from other failures of the address of
//! a server. It is pure: whoever talks to the server asks here what an answer means.
//!
//! When the visits run out, Cloudflare answers for the server: `429`, with a page or a line that has
//! the error `1027`. When it is the time of the rooms, the server says it: `429` and nothing else. A
//! `503` of the server is a failure of Cloudflare, which passes sooner.

use chrono::{DateTime, Days, NaiveTime, Utc};
use regex::Regex;
use std::sync::OnceLock;

/// The account used up what the free plan gives for a day.
const DAILY: &str = "1027";
/// How much of an answer is looked at.
const LOOK: usize = 64 * 1024;

/// When the server works again, if what it answered is that the limit was reached.
pub fn renews(status: u16, body: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let daily = match error(body) {
        Some(code) => code == DAILY,
        // Another 429, such as the one for too many visits at once, says which one it is.
        None => status == 429,
    };
    daily.then(|| next_midnight(now))
}

/// The number of the error of Cloudflare that an answer has.
fn error(body: &str) -> Option<&str> {
    static ERROR: OnceLock<Option<Regex>> = OnceLock::new();
    // `error code: 1027`, `Error 1027`, `"error_code":1027`, `<b class="h1">Error</b> <i>1027`:
    // what goes in the tags of a page does not count.
    let pattern = r"(?i)\berror(?:<[^>]{0,200}>|[^0-9<]){0,40}?(1[0-9]{3})\b";
    let regex = ERROR.get_or_init(|| Regex::new(pattern).ok()).as_ref()?;
    let mut end = body.len().min(LOOK);
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    Some(regex.captures(body.get(..end)?)?.get(1)?.as_str())
}

/// The free plan counts by days of UTC.
fn next_midnight(now: DateTime<Utc>) -> DateTime<Utc> {
    let today = now.date_naive();
    let next = today.checked_add_days(Days::new(1)).unwrap_or(today);
    next.and_time(NaiveTime::MIN).and_utc()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn the_daily_limit_is_told_apart() {
        let now = at("2026-12-30T17:20:00Z");
        let midnight = Some(at("2026-12-31T00:00:00Z"));
        for (status, body) in [
            (429, "error code: 1027"),
            (429, ""),
            (429, "Too many requests"),
            (200, "<title>Error 1027 | ymd</title>"),
            (503, r#"{"error_code":1027,"ray_id":"8f1015aa"}"#),
            (429, r#"<span class="cf-error-code">1027</span>"#),
            (530, "<h1>Error</h1>\n<span>1027</span>"),
            (
                429,
                r#"<h2 class="h2"><span>Error</span> <b class="col-1500">1027</b></h2>"#,
            ),
        ] {
            assert_eq!(renews(status, body, now), midnight, "{status} {body}");
        }
        for (status, body) in [
            (200, r#"{"ymd":"rooms","version":1}"#),
            (404, "error code: 1042"),
            (429, "error code: 1015"),
            (500, "error code: 1101"),
            (503, ""),
            (403, "10271 errors"),
            (404, "error 10270"),
            (404, "1027"),
            (404, r#"<b>Error</b> <i class="w-1027">404</i>"#),
        ] {
            assert_eq!(renews(status, body, now), None, "{status} {body}");
        }
    }

    #[test]
    fn it_starts_again_at_midnight_of_utc() {
        for (now, next) in [
            ("2026-12-31T00:00:00Z", "2027-01-01T00:00:00Z"),
            ("2026-12-31T23:59:59Z", "2027-01-01T00:00:00Z"),
            ("2028-02-28T12:00:00Z", "2028-02-29T00:00:00Z"),
        ] {
            assert_eq!(renews(429, "", at(now)), Some(at(next)), "{now}");
        }
    }

    #[test]
    fn a_long_answer_is_not_read_whole() {
        let long = format!("{}ñerror code: 1027", "ñ".repeat(LOOK));
        assert_eq!(renews(503, &long, Utc::now()), None);
    }
}
