//! What the report dialog keeps between frames: its fields' text and the
//! dropdown that's open.

use rune::TextEdit;

#[derive(Default)]
pub struct Ui {
    /// The report's menu request these belong to.
    pub request: u64,
    /// Free text fields, by the menu's page and element name.
    pub texts: Vec<(u32, String, TextEdit)>,
    /// The element whose dropdown is open.
    pub open: Option<String>,
}

impl Ui {
    pub fn text(&self, page: u32, name: &str) -> Option<&TextEdit> {
        self.texts
            .iter()
            .find(|(at, field, _)| *at == page && field == name)
            .map(|(_, _, edit)| edit)
    }

    /// The field, made holding `text` the first time.
    pub fn field(&mut self, page: u32, name: &str, text: &str) -> &mut TextEdit {
        let found = self
            .texts
            .iter()
            .position(|(at, field, _)| *at == page && field == name);
        let index = found.unwrap_or_else(|| {
            self.texts
                .push((page, name.to_owned(), TextEdit::new(text)));
            self.texts.len() - 1
        });
        &mut self.texts[index].2
    }
}
