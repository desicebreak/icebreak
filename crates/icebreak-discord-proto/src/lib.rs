//! What Discord says, and what the account looks like: the payload and data
//! types, the HTTP client's setup and the gateway's WebSocket. No session and
//! no voice: `icebreak-discord-api` and `icebreak-discord-voice-net` build
//! on this. See docs/discord/README.md.

pub mod activity;
pub mod activity_feed;
pub mod client;
pub mod collectibles;
pub mod components;
pub mod connected_apps;
mod conversions;
mod directory;
pub mod embed;
pub mod event;
pub mod favorites;
pub mod forum;
pub mod frecency;
pub mod game_card;
pub mod gifs;
pub mod gift;
pub mod guild;
pub mod ids;
pub mod invite;
pub mod legacy;
pub mod limits;
pub mod link;
pub mod marked;
pub mod member_list;
pub mod message;
pub mod net;
pub mod notifications;
pub mod oauth;
pub mod onboarding;
pub mod profile;
pub mod profile_effect;
pub mod ready;
pub mod saved;
pub mod scheduled_event;
pub mod search;
pub mod server_marks;
pub mod server_settings;
pub mod settings;
pub mod snapshot;
pub mod soundboard;
pub mod stickers;
pub mod stream;
pub mod threads;
pub mod unread;
pub mod websocket;
pub mod widgets;
pub mod wishlist;
