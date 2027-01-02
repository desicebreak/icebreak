use super::*;

impl Discord {
    /// The menu for reporting a `message` or a `guild`, as Discord sends it.
    pub async fn report_menu(&self, kind: &str) -> Result<Value> {
        self.api.report_menu(kind).await
    }

    /// Files the report of a `message` or a `guild`.
    pub async fn report(&self, kind: &str, body: &Value) -> Result<()> {
        self.api.report(kind, body).await
    }
}
