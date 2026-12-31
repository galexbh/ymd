//! «Exportar diagnóstico».

use super::{blocking, App};
use crate::diagnostics::export::{self, InfoInput};
use crate::model::CmdResult;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

impl App {
    /// Writes the zip at `out`, as a `.zip` if it says no other thing, and returns where it is.
    /// Built locally; nothing is uploaded.
    pub async fn export_diagnostics(
        &self,
        mut out: PathBuf,
        os_version: String,
    ) -> CmdResult<PathBuf> {
        if out.extension().is_none() {
            out.set_extension("zip");
        }
        let report = self.tools_report(false).await.ok();
        let settings = self.core.settings();
        let history = Arc::clone(&self.core.history);
        let albums = blocking(move || history.count_albums()).await.ok();
        let info = export::info_text(&InfoInput {
            app_version: env!("CARGO_PKG_VERSION"),
            os: std::env::consts::OS,
            os_version,
            arch: std::env::consts::ARCH,
            locale: self.core.shell.locale(),
            settings: &settings,
            deps: report.as_ref(),
            albums,
        });
        let logs = self.core.paths().logs_dir();
        let out =
            blocking(move || export::write_zip(&out, &info, &logs, SystemTime::now()).map(|_| out))
                .await?;
        tracing::info!("diagnostics exported");
        Ok(out)
    }
}
