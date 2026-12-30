//! The permission that the person makes, in a page of Cloudflare that is already filled in. ymd takes
//! it from the clipboard once it is there, only while the person is in that step, and only what can
//! be nothing else ([`parse`]). They can also paste it in the window.
//!
//! ymd cannot delete it: the person does, in the same page. The window opens it both times, once it
//! has said what there is to do in it.

use super::api::{Api, Failure};
use super::permission::{Permission, Person, Way};
use super::{CloudEnv, Pace};
use crate::addon::{blocking, Later};
use std::sync::Arc;
use tokio::time::Instant;
use url::Url;

/// Where they are made and deleted.
const PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens";
/// What ymd needs, in the words of that page.
const NEEDS: &str = r#"[{"key":"workers_scripts","type":"edit"}]"#;
/// How every one that is made now begins. The older ones look like anything else, such as the
/// number of a commit, and none that ymd has asked for is one of them.
const BEGINS: &str = "cfut_";
/// What goes after it: 40 characters, and some more to check them.
const REST: std::ops::RangeInclusive<usize> = 41..=80;

pub(super) struct ByHand {
    pub env: Arc<dyn CloudEnv>,
    pub api: Arc<Api>,
    pub pace: Pace,
}

impl ByHand {
    /// Looks at the clipboard, once.
    async fn look(&self) -> Result<Option<Permission>, Failure> {
        let env = Arc::clone(&self.env);
        let found = blocking(move || {
            let found = env.clipboard().as_deref().and_then(parse);
            if found.is_some() {
                // So that nothing else finds it.
                env.clear_clipboard();
            }
            Ok(found)
        });
        found.await.map_err(|e| Failure::refused(e.detail))
    }
}

impl Way for ByHand {
    fn ask<'a>(&'a self, person: Person<'a>) -> Later<'a, Result<Option<Permission>, Failure>> {
        let Person {
            gone,
            show,
            mut pasted,
        } = person;
        Box::pin(async move {
            show(page()?);
            let until = Instant::now() + self.pace.by_hand;
            let mut gone = std::pin::pin!(gone.wait());
            while Instant::now() < until {
                tokio::select! {
                    biased;
                    Some(permission) = pasted.recv() => {
                        // It comes from the clipboard, and does not stay there.
                        if let Err(e) = self.look().await {
                            log::warn!("rooms: the clipboard: {}", e.kind());
                        }
                        return Ok(Some(permission));
                    }
                    () = &mut gone => return Ok(None),
                    () = tokio::time::sleep(self.pace.poll) => {}
                }
                if let Some(permission) = self.look().await? {
                    return Ok(Some(permission));
                }
            }
            Err(super::nobody())
        })
    }

    fn check<'a>(&'a self, permission: &'a Permission) -> Later<'a, Result<(), Failure>> {
        Box::pin(self.api.verify(permission))
    }

    fn give_back(&self, _: Permission) -> Later<'_, bool> {
        Box::pin(std::future::ready(false))
    }

    fn page(&self) -> &'static str {
        PAGE
    }
}

/// The page with what ymd needs filled in.
fn page() -> Result<String, Failure> {
    let filled = [
        ("permissionGroupKeys", NEEDS),
        ("accountId", "*"),
        ("zoneId", "all"),
        ("name", "ymd"),
    ];
    let page = Url::parse_with_params(PAGE, filled);
    Ok(page.map_err(|e| Failure::refused(e.to_string()))?.into())
}

/// `text` if it is a permission and nothing else.
pub(super) fn parse(text: &str) -> Option<Permission> {
    let text = text.trim();
    let rest = text.strip_prefix(BEGINS)?;
    let its = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    let is_one = REST.contains(&rest.len()) && rest.bytes().all(its);
    is_one.then(|| Permission::by_hand(text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In two pieces, so that nobody takes them for real ones that got out.
    const REST_OF_ONE: &str = "ExampleExampleExampleExampleExampleExamp1a2b3c4d";
    const REAL: &str = concat!("cfut_", "ExampleExampleExampleExampleExampleExamp1a2b3c4d");

    #[test]
    fn only_a_permission_is_one() {
        let found = parse(&format!("  {REAL}\r\n")).unwrap();
        assert_eq!(found.secret(), REAL);
        for other in [
            "",
            "cfut_",
            "cfut_short",
            // An older one, which could be the number of a commit.
            "0123456789abcdef0123456789abcdef01234567",
            // The key of the whole account, and the one of another program.
            &format!("cfk_{REST_OF_ONE}"),
            &format!("cfoat_{REST_OF_ONE}"),
            "cfut_ExampleExampleExample ExampleExampleExamp1a2b3c4d",
            "cfut_ExampleExampleExample/../ExampleExampleExamp1a2b",
            &format!("curl -H 'Authorization: Bearer {REAL}'"),
            &format!("{REAL}{}", "a".repeat(80)),
        ] {
            assert!(parse(other).is_none(), "{other}");
        }
    }

    #[test]
    fn the_page_is_filled_in() {
        assert_eq!(
            page().unwrap(),
            "https://dash.cloudflare.com/profile/api-tokens?permissionGroupKeys=\
             %5B%7B%22key%22%3A%22workers_scripts%22%2C%22type%22%3A%22edit%22%7D%5D\
             &accountId=*&zoneId=all&name=ymd"
        );
    }
}
