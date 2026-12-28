//! Cookies and accounts.

use super::{blocking, App, Core};
use crate::auth::cookies;
use crate::model::{CmdResult, CookieSource, CookieTestResult};

impl App {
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
