//! The crash dialog, for the Rune window: shown by the process that failed,
//! once the window ended, through the system's own message dialog
//! (`rune::MessageDialog`: AppKit's alert, Windows' task dialog, `zenity`
//! or `kdialog` on Linux) instead of a child process drawing its own window.
//! It needs no window, GPU or event loop, which a failed start may not
//! have. Where the system has no dialog (Linux without `zenity` or
//! `kdialog`, no display, a headless run) it says so, and the caller
//! logs the failure.
//!
//! The report's folder opens from the dialog; the page for a bug report is
//! named in its text, as Rune opens a link only from a window.

use std::path::Path;

use rune::{MessageButton, MessageDialog, MessageResult};

const TITLE: &str = "Icebreak crashed";
const ISSUE: &str = "https://github.com/desicebreak/icebreak/issues/new?template=bug_report.yml";

fn dialog(report: Option<&Path>) -> MessageDialog {
    let detail = report.map_or_else(
        || "The crash report could not be saved.".to_owned(),
        |path| {
            format!(
                "Crash report saved to:\n{}\n\nReview the report for private data before sharing it.",
                path.display()
            )
        },
    );
    let mut dialog = MessageDialog::error(TITLE)
        .title(TITLE)
        .detail(format!("{detail}\n\nTo report the bug, open {ISSUE}"));
    if report.is_some() {
        dialog = dialog.button(MessageButton::default_action("Show Report"));
    }
    dialog.button(MessageButton::cancel("Close"))
}

/// Shows the dialog, and the report in its folder if asked; whether the
/// system showed one.
pub fn show(report: Option<&Path>) -> bool {
    let result = dialog(report).try_show();
    if result == MessageResult::Clicked(0)
        && let Some(path) = report
        && let Err(error) = rune::reveal_path(path)
    {
        tracing::warn!(%error, "could not show the crash report");
    }
    result.is_supported()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_report_can_be_shown_and_the_page_for_a_bug_is_named() {
        let dialog = dialog(Some(Path::new("/data/crash-reports/icebreak-crash-1.txt")));
        let labels: Vec<_> = dialog
            .effective_buttons()
            .iter()
            .map(|b| b.label().to_owned())
            .collect();
        assert_eq!(labels, ["Show Report", "Close"]);
        let detail = dialog.detail_text().unwrap_or_default();
        assert!(detail.contains("icebreak-crash-1.txt"));
        assert!(detail.contains(ISSUE));
    }

    #[test]
    fn without_a_saved_report_only_close_is_offered() {
        let dialog = dialog(None);
        let labels: Vec<_> = dialog
            .effective_buttons()
            .iter()
            .map(|b| b.label().to_owned())
            .collect();
        assert_eq!(labels, ["Close"]);
        assert!(
            dialog
                .detail_text()
                .unwrap_or_default()
                .contains("could not be saved")
        );
    }
}
