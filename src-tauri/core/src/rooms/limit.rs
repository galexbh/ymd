//! When the server of a room works again, if what it answers is that the account of its host used up
//! what the free plan of Cloudflare gives for a day.

use chrono::{DateTime, Days, NaiveTime, Utc};

/// The error of Cloudflare for that.
const DAILY: &str = "error code: 1027";

/// The free plan counts by days of UTC.
pub fn renews(status: u16, body: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let daily = body.contains(DAILY) || (status == 429 && !body.contains("error code"));
    let today = now.date_naive();
    let next = today.checked_add_days(Days::new(1)).unwrap_or(today);
    daily.then(|| next.and_time(NaiveTime::MIN).and_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_apart_from_other_failures() {
        let now = "2026-12-31T17:20:00Z".parse().unwrap();
        let next = "2027-01-01T00:00:00Z".parse().ok();
        for (status, body, until) in [
            (429, "error code: 1027", next),
            (429, "", next),
            (503, "error code: 1027", next),
            (429, "error code: 1015", None),
            (503, "", None),
            (404, "", None),
        ] {
            assert_eq!(renews(status, body, now), until, "{status} {body}");
        }
    }
}
