//! Reporting a message or a server: asking for Discord's menu, walking it as
//! the person presses, and sending the report when they submit. Nothing is
//! sent before.

use std::sync::Arc;

use icebreak_app_state::prelude::*;
use icebreak_app_state::{ReportDialog, ReportFlow, ReportSending, ReportStage};
use icebreak_model::{
    chat::{ChatMessage, Delivery},
    report::{ReportButton, ReportMenu},
};

/// Whether `message` of `room` can be reported: someone else's, on a network
/// that takes reports, sent, and written rather than a system line.
pub fn can_report(state: &AppState, message: &ChatMessage) -> bool {
    !message.own
        && !message.deleted
        && message.notice.is_none()
        && message.delivery == Delivery::default()
        && ids::item_order(&message.item).is_some()
        && state.room_of(&message.item).is_some_and(|room| {
            state
                .rooms
                .iter()
                .any(|known| known.id == *room && known.capabilities.contains(Capability::Report))
        })
}

pub trait ReportActions {
    fn report_action(&mut self, action: ReportAction) -> Vec<Effect>;
    /// The menu asked for by `request` came, or didn't.
    fn report_menu_arrived(&mut self, request: u64, result: Result<Arc<ReportMenu>, String>);
    /// The report sent by `request` went in, or didn't.
    fn report_sent(&mut self, request: u64, result: Result<(), String>);
}

trait ReportHelpers {
    fn open_report(&mut self, item: &str) -> Vec<Effect>;
    fn open_server_report(&mut self, server: String) -> Vec<Effect>;
    fn ask_report_menu(&mut self) -> Vec<Effect>;
    fn submit_report(&mut self) -> Vec<Effect>;
    fn report_flow(&mut self) -> Option<&mut ReportFlow>;
}

impl ReportActions for Application {
    fn report_action(&mut self, action: ReportAction) -> Vec<Effect> {
        match action {
            ReportAction::Open(item) => return self.open_report(&item),
            ReportAction::OpenServer(server) => return self.open_server_report(server),
            ReportAction::Close => self.state.report = None,
            ReportAction::Back => {
                if let Some(flow) = self.report_flow() {
                    flow.back();
                }
            }
            ReportAction::Retry => {
                return match self.state.report.as_ref().map(|report| &report.stage) {
                    Some(ReportStage::Failed(_)) => self.ask_report_menu(),
                    Some(ReportStage::Walking(flow))
                        if matches!(flow.sending, ReportSending::Failed(_)) =>
                    {
                        self.submit_report()
                    }
                    _ => vec![],
                };
            }
            ReportAction::Choose(index) => {
                if self.report_flow().is_some_and(|flow| flow.choose(index)) {
                    return self.submit_report();
                }
            }
            ReportAction::Press => {
                let Some(flow) = self.report_flow() else {
                    return vec![];
                };
                let button = flow.page().and_then(|page| page.button);
                if flow.sending == ReportSending::Sent {
                    self.state.report = None;
                    return vec![];
                }
                match button {
                    Some(ReportButton::Next(_)) => {
                        if flow.advance() {
                            return self.submit_report();
                        }
                    }
                    Some(ReportButton::Submit) if flow.sending == ReportSending::No => {
                        return self.submit_report();
                    }
                    Some(ReportButton::Done | ReportButton::Cancel) => self.state.report = None,
                    _ => {}
                }
            }
            ReportAction::Toggle { element, value } => {
                if let Some(flow) = self.report_flow() {
                    flow.toggle(&element, &value);
                }
            }
            ReportAction::Set { element, value } => {
                if let Some(flow) = self.report_flow() {
                    flow.set(&element, &value);
                }
            }
        }
        vec![]
    }

    fn report_menu_arrived(&mut self, request: u64, result: Result<Arc<ReportMenu>, String>) {
        if let Some(report) = &mut self.state.report
            && report.request == request
            && matches!(report.stage, ReportStage::Loading)
        {
            report.stage = match result {
                Ok(menu) => ReportStage::Walking(Box::new(ReportFlow::new(menu))),
                Err(reason) => ReportStage::Failed(reason),
            };
        }
    }

    fn report_sent(&mut self, request: u64, result: Result<(), String>) {
        if self
            .state
            .report
            .as_ref()
            .is_some_and(|report| report.request == request)
            && let Some(flow) = self.report_flow()
            && flow.sending == ReportSending::Sending
        {
            flow.sending = match result {
                Ok(()) => ReportSending::Sent,
                Err(reason) => ReportSending::Failed(reason),
            };
        }
    }
}

impl ReportHelpers for Application {
    fn open_report(&mut self, item: &str) -> Vec<Effect> {
        let state = &self.state;
        let Some(message) = state
            .message(item)
            .filter(|message| can_report(state, message))
        else {
            return vec![];
        };
        let Some(room) = state.room_of(item).cloned() else {
            return vec![];
        };
        let mut excerpt =
            icebreak_model::chat::notification_text(&icebreak_text::spoiler::hide(&message.body));
        if excerpt.is_empty() {
            let names: Vec<&str> = message
                .attachments
                .iter()
                .map(|attachment| attachment.name.as_str())
                .collect();
            excerpt = names.join(", ");
        }
        self.state.report = Some(Box::new(ReportDialog {
            request: 0,
            room,
            item: item.to_owned(),
            author: message.author.clone(),
            user: ids::sender_of(&message.sender).map(str::to_owned),
            excerpt,
            stage: ReportStage::Loading,
        }));
        self.ask_report_menu()
    }

    fn open_server_report(&mut self, server: String) -> Vec<Effect> {
        let Some(name) = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server && known.discord)
            .map(|known| known.name.clone())
        else {
            return vec![];
        };
        self.state.report = Some(Box::new(ReportDialog {
            request: 0,
            room: server,
            item: String::new(),
            author: name,
            user: None,
            excerpt: String::new(),
            stage: ReportStage::Loading,
        }));
        self.ask_report_menu()
    }

    fn ask_report_menu(&mut self) -> Vec<Effect> {
        let Some(report) = &mut self.state.report else {
            return vec![];
        };
        self.state.last_ask += 1;
        report.request = self.state.last_ask;
        report.stage = ReportStage::Loading;
        vec![Effect::Backend(Command::Room(RoomCommand::ReportMenu {
            request: report.request,
            room: report.room.clone(),
        }))]
    }

    fn submit_report(&mut self) -> Vec<Effect> {
        let Some(report) = &mut self.state.report else {
            return vec![];
        };
        let ReportStage::Walking(flow) = &mut report.stage else {
            return vec![];
        };
        let Some(submission) = flow.submit(&report.item) else {
            return vec![];
        };
        vec![Effect::Backend(Command::Room(RoomCommand::Report {
            request: report.request,
            room: report.room.clone(),
            report: Box::new(submission),
        }))]
    }

    fn report_flow(&mut self) -> Option<&mut ReportFlow> {
        match &mut self.state.report.as_mut()?.stage {
            ReportStage::Walking(flow) => Some(flow),
            _ => None,
        }
    }
}
