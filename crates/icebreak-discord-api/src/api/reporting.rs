//! Discord's in-app reports, version 3: the menu of questions a report
//! walks, and the report submitted from it; see
//! <https://docs.discord.food/resources/reports>.

use super::*;

impl Api {
    /// The menu for reporting a message, its newest variant.
    pub async fn message_report_menu(&self) -> Result<Value> {
        self.json(self.request(Method::GET, "/reporting/menu/message"))
            .await
    }

    /// Files the report of a message, `body` as its menu was walked.
    pub async fn report_message(&self, body: &Value) -> Result<()> {
        self.json(with_json(
            self.request(Method::POST, "/reporting/message"),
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
