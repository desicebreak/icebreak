//! The state each area of the window keeps between frames.

pub mod calls;
pub mod chrome;
pub mod display;
pub mod menus;
pub mod messages;
pub mod profile;
pub mod rail;
pub mod search;
pub mod server_admin;
pub mod servers;
pub mod settings;
pub mod themes;
pub mod titlebar;

#[derive(Default)]
#[allow(dead_code, reason = "an area keeps state once its port needs it")]
pub struct Areas {
    pub calls: calls::Ui,
    pub chrome: chrome::Ui,
    pub display: display::Ui,
    pub menus: menus::Ui,
    pub rail: rail::Ui,
    pub messages: messages::Ui,
    pub profile: profile::Ui,
    pub search: search::Ui,
    pub server_admin: server_admin::Ui,
    pub servers: servers::Ui,
    pub settings: settings::Ui,
    pub themes: themes::Ui,
    pub titlebar: titlebar::Ui,
}
