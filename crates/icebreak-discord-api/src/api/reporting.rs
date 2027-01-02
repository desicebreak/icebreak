//! Discord's in-app reports, version 3: the menu of questions a report
//! walks, and the report submitted from it; see
//! <https://docs.discord.food/topics/reports>.

use super::*;

impl Api {
    /// The menu for reporting a `kind` (`message` or `guild`), its newest
    /// variant.
    pub async fn report_menu(&self, kind: &str) -> Result<Value> {
        self.json(self.request(Method::GET, &format!("/reporting/menu/{kind}")))
            .await
    }

    /// Files the report of a `kind`, `body` as its menu was walked.
    pub async fn report(&self, kind: &str, body: &Value) -> Result<()> {
        self.json(with_json(
            self.request(Method::POST, &format!("/reporting/{kind}")),
            body,
        ))
        .await
        .and_then(|answer| {
            answer["report_id"]
                .is_string()
                .then_some(())
                .context("Discord's answer named no report")
        })
    }
}
