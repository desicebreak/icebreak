use super::*;

impl Discord {
    /// The menu for reporting a message, as Discord sends it.
    pub async fn message_report_menu(&self) -> Result<Value> {
        self.api.message_report_menu().await
    }

    /// Files the report of a message.
    pub async fn report_message(&self, body: &Value) -> Result<()> {
        self.api.report_message(body).await
    }
}
