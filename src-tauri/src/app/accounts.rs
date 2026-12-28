//! Cookies and accounts.

use super::{blocking, App, Core};
use crate::auth::cookies;
use crate::model::{CmdResult, CookieSource, CookieTestResult, SiteCredential};
use std::sync::Arc;

impl App {
    /// The accounts there are, without their passwords.
    pub async fn accounts(&self) -> CmdResult<Vec<SiteCredential>> {
        let keychain = Arc::clone(&self.core.keychain);
        blocking(move || keychain.list()).await
    }

    /// Keeps the account of a site, as it was typed or pasted: the spaces around it are not part
    /// of it, but those of a password can be. Returns the accounts there are.
    pub async fn save_account(
        &self,
        extractor: String,
        username: String,
        password: String,
    ) -> CmdResult<Vec<SiteCredential>> {
        let keychain = Arc::clone(&self.core.keychain);
        blocking(move || {
            keychain.set(extractor.trim(), username.trim(), &password)?;
            keychain.list()
        })
        .await
    }

    /// Deletes the account of a site. Returns the ones that are left.
    pub async fn delete_account(&self, extractor: String) -> CmdResult<Vec<SiteCredential>> {
        let keychain = Arc::clone(&self.core.keychain);
        blocking(move || {
            keychain.delete(&extractor)?;
            keychain.list()
        })
        .await
    }

    /// Tests a cookie source without saving it.
    pub async fn test_cookies(&self, source: CookieSource) -> CmdResult<CookieTestResult> {
        let tools = self.core.tools().await;
        let paths = self.core.paths();
        // yt-dlp gets a throwaway copy of the jar (deleted when `_jar` drops).
        let (args, _jar) = blocking(move || {
            let args = crate::auth::args_for(&source, &paths, false, &Core::helper_exe(), None);
            cookies::ephemeral_args(&args, &paths.tmp_dir())
        })
        .await?;
        let settings = self.core.settings();
        Ok(cookies::test(&tools, &settings.network, &args).await)
    }
}
