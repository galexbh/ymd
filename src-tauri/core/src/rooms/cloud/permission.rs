//! The permission to change the servers of the Cloudflare account of the person, and the two ways
//! there are to get one.
//!
//! It opens far more than what ymd needs, so ymd uses it once and gives it back. It is only in
//! memory: [`Permission`] cannot be printed, copied nor saved.

use super::api::Failure;
use crate::addon::{Gone, Later};
use tokio::sync::mpsc;

/// Without `Debug`, `Clone` nor `Serialize`, on purpose.
pub struct Permission {
    token: String,
    /// What would bring another one, if it came with it.
    renewal: Option<String>,
}

impl Permission {
    pub(super) fn signed_in(token: String, renewal: Option<String>) -> Self {
        Self { token, renewal }
    }

    pub(super) fn by_hand(token: String) -> Self {
        Self {
            token,
            renewal: None,
        }
    }

    /// For the header of a request, and nowhere else.
    pub(super) fn secret(&self) -> &str {
        &self.token
    }

    /// Everything that has to be made useless. What brings another one goes first.
    pub(super) fn secrets(&self) -> impl Iterator<Item = &str> {
        let renewal = self.renewal.as_deref();
        renewal.into_iter().chain([self.token.as_str()])
    }

    /// `text` without it.
    pub(super) fn hide(&self, text: &str) -> String {
        text.replace(&self.token, "…")
    }
}

/// The person, while ymd waits for them to give a permission.
pub struct Person<'a> {
    /// They do not want to any more.
    pub gone: Gone,
    /// Tells them in which page it is.
    pub show: &'a (dyn Fn(String) + Send + Sync),
    /// What they give in the window.
    pub pasted: mpsc::Receiver<Permission>,
}

/// A way to get a permission from the person, and to give it back.
pub trait Way: Send + Sync {
    /// Waits for the person to give it. Nothing if they left before: from the moment they give it,
    /// it goes on to its end, so that none is left without giving back.
    fn ask<'a>(&'a self, person: Person<'a>) -> Later<'a, Result<Option<Permission>, Failure>>;

    /// Whether Cloudflare takes it, if there is a way to know it before using it.
    fn check<'a>(&'a self, permission: &'a Permission) -> Later<'a, Result<(), Failure>>;

    /// Makes it useless. Says whether it is.
    fn give_back(&self, permission: Permission) -> Later<'_, bool>;

    /// Where the person takes away one that ymd could not give back.
    fn page(&self) -> &'static str;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a type has a trait: the constant of the type goes before the one of `Without`, and
    /// is only there if it has it.
    macro_rules! has {
        ($type:ty: $($path:tt)+) => {{
            #[allow(dead_code)] // Nobody uses it when the type has the trait.
            trait Without {
                const HAS: bool = false;
            }
            impl<T: ?Sized> Without for T {}
            struct Of<T: ?Sized>(std::marker::PhantomData<T>);
            #[allow(dead_code)]
            impl<T: ?Sized + $($path)+> Of<T> {
                const HAS: bool = true;
            }
            <Of<$type>>::HAS
        }};
    }

    #[test]
    fn it_cannot_be_printed_nor_saved() {
        assert!(has!(String: std::fmt::Debug), "the check itself");
        for shows in [
            has!(Permission: std::fmt::Debug),
            has!(Permission: std::fmt::Display),
            has!(Permission: serde::Serialize),
            has!(Permission: Clone),
            has!(super::super::HostKey: std::fmt::Debug),
            has!(super::super::HostKey: serde::Serialize),
            has!(super::super::HostServer: std::fmt::Debug),
        ] {
            assert!(!shows);
        }
    }

    #[test]
    fn it_does_not_stay_in_a_text() {
        let permission = Permission::signed_in("cfoat_1".into(), Some("again".into()));
        assert_eq!(permission.hide("no cfoat_1, no"), "no …, no");
        assert_eq!(
            permission.secrets().collect::<Vec<_>>(),
            ["again", "cfoat_1"]
        );
    }
}
