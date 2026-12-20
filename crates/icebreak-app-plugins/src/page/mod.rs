//! Settings → Plugins, from the application's side: what the page shows, and
//! what its requests do.
//!
//! The page reaches the runtime through [`icebreak_app_state::plugins::page::Source`], which
//! the interface's half (`src/ui/plugin_settings.rs`) implements over
//! [`Application::plugins_page`]; a request comes back here as an [`Action`], so
//! the runtime stays the only writer of a plugin's state.
//!
//! [`Application::plugins_page`] is a copy of what the runtime knows, taken when
//! the page draws itself: the page holds no lock and nothing is kept while it's
//! closed. With no plugin enabled there is no runtime either, and the page's one
//! question is whether plugins could run at all.

use super::Action as PluginAction;
use crate::prelude::*;
use icebreak_app_state::plugins::installing;
use icebreak_app_state::plugins::marketplace::{self, Catalog as Registry};
use icebreak_app_state::plugins::page::{
    self, Bulk, BulkRow, BulkState, Catalog, FetchError, Find, Helper, Progress, Request, Step,
};
use icebreak_app_state::plugins::spawn;
use icebreak_app_state::state::plugins::page::{
    Ask, BringState, BulkRun, CATALOG_FRESH, CATALOG_REVISIT, Ready, Then,
};
use icebreak_app_state::{Action as AppAction, Application, Effect as AppEffect};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::capability::HostPattern;
use std::sync::Arc;

mod bring;
mod market;
mod updates;

pub use bring::PluginsPageHelpers;
pub use market::PluginsPageMarket;
pub use updates::PluginsPageUpdates;
/// What the window asks of this area.
pub trait PluginsPageQueries {
    /// What Settings → Plugins shows: a row per installed plugin, what each is
    /// doing, and what the helper is doing.
    fn plugins_page(&self) -> page::View;
    /// A plugin's settings, for the window to test its manifest's menu rows
    /// against.
    fn plugin_setting_values(&self, plugin: &str) -> Option<serde_json::Value>;
}

#[doc(hidden)]
pub trait PluginsPageActions {
    /// Carries out what the page asked for, and hands back what the interface
    /// has to do about it.
    ///
    /// An install, a removal, a switch or a folder loaded changes which
    /// plugins are on, so what the window draws for them is checked here too,
    /// with the click, rather than only when the statuses arrive.
    fn plugins_page_request(&mut self, request: Request) -> Vec<AppEffect>;
    /// Applies one setting's change, which the runtime makes true at once: the
    /// value is checked as the form declares it, stored, and handed to the
    /// running instance.
    /// Whether a plugin's menu rows follow one of its settings.
    fn plugin_menus_follow_settings(&self, plugin: &str) -> bool;
    /// What a fetch found, or why it found nothing: the notice's answer.
    fn plugins_fetched(
        &mut self,
        url: String,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect>;
    /// The marketplace was read, or it couldn't be: its listings take the
    /// place of the tab's spinner, and a plugin the registry took down for a
    /// security reason is said where the person is looking.
    fn plugins_catalog_read(
        &mut self,
        source: String,
        result: Result<Box<Registry>, String>,
    ) -> Vec<AppEffect>;
    /// The window came back to the front with the page open: a registry copy
    /// read some minutes ago is read again, so the list and the updates it
    /// offers are what the registry holds now.
    fn plugins_catalog_revisit(&mut self) -> Vec<AppEffect>;
    /// The pictures the marketplace's rows ask for: an icon's address is
    /// decoded from the catalog's own bytes here, so a row off screen costs
    /// nothing and a picture is made only where it shows. Everything else goes
    /// on to the backend, which is what fetches pictures from the network.
    #[cfg(feature = "plugins")]
    fn plugin_icons(&mut self, urls: Vec<String>) -> Vec<String>;
}

impl PluginsPageQueries for Application {
    fn plugins_page(&self) -> page::View {
        let mut view = match self.state.plugins.as_deref() {
            Some(plugins) => plugins.page(),
            None => page::View {
                helper: if spawn::program().is_ok() {
                    Helper::Stopped
                } else {
                    Helper::Missing
                },
                ..page::View::default()
            },
        };
        // The fetch and its review are the page's own: the runtime's view can't
        // hold a plugin that isn't installed yet.
        view.find = self.plugin_page.find.clone();
        view.progress = self.plugin_page.progress.clone();
        view.bulk = self.plugin_page.bulk.as_ref().map(|run| Bulk {
            rows: run.rows.clone(),
            turn_on: run.turn_on,
        });
        view.catalog = self.plugin_page.catalog.clone();
        view.bring = self.plugin_page.bring.view.clone();
        // What the registry lists is what makes a plugin's origin The
        // marketplace, and what says whether a newer commit is listed. It is
        // read here rather than kept in the row, so a page with no catalog
        // says nothing about a marketplace it hasn't read.
        if let Some(registry) = &self.plugin_page.registry {
            registry.describe(&mut view.installed);
        }
        // What "Turn them back on" would restore is safe mode's, not the
        // runtime's: it outlives the plugins being off.
        view.all_off = self.plugins_all_off();
        // The routes a plugin's page lists name their channel or server.
        for plugin in &mut view.installed {
            for route in &mut plugin.rates {
                route.route = self.route_words(&route.route);
            }
        }
        view
    }

    fn plugin_setting_values(&self, plugin: &str) -> Option<serde_json::Value> {
        let plugin = PluginId::parse(plugin).ok()?;
        self.state.plugins.as_ref()?.setting_values(&plugin)
    }
}

impl PluginsPageActions for Application {
    fn plugins_page_request(&mut self, request: Request) -> Vec<AppEffect> {
        let mut effects = self.plugins_page_answer(request);
        effects.extend(self.plugins_interface_moved());
        effects
    }

    fn plugin_menus_follow_settings(&self, plugin: &str) -> bool {
        self.state.plugins.as_ref().is_some_and(|plugins| {
            plugins
                .interfaces()
                .iter()
                .any(|manifest| manifest.id == plugin && manifest.menus_follow_settings())
        })
    }

    fn plugins_fetched(
        &mut self,
        url: String,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect> {
        let ask = self.plugin_page.asks.remove(&url);
        if let Some(ask @ Ask::Bring { .. }) = &ask {
            return self.plugins_bring_fetched(ask, result);
        }
        let mut effects = Vec::new();
        match result {
            Ok(fetched) => {
                let Some(ask) = ask else {
                    // Add from URL: nothing reviewed it, and the dialog says so.
                    if matches!(self.plugin_page.find, Find::Fetching { .. }) {
                        self.plugin_page.find = Find::Idle;
                    }
                    let review = fetched.review();
                    self.plugins_review_ready(fetched, review);
                    return effects;
                };
                self.plugins_marketplace_fetched(ask, url, fetched, &mut effects);
            }
            Err(error) => {
                self.plugins_fetch_failed(ask.as_ref(), url, FetchError::Unreachable(error));
            }
        }
        // A selection's next plugin starts once this one has an answer.
        if self.plugin_page.bulk.is_some() {
            self.plugins_bulk_next();
        }
        effects
    }

    fn plugins_catalog_read(
        &mut self,
        source: String,
        result: Result<Box<Registry>, String>,
    ) -> Vec<AppEffect> {
        let refreshed = std::mem::take(&mut self.plugin_page.refreshing);
        let waiting = std::mem::take(&mut self.plugin_page.after_refresh);
        // The page may have closed while the registry was being read. Holding
        // the answer then would keep the catalog, its entries and its icons
        // alive with no page to show them, which is exactly what closing it is
        // for.
        if !self.plugin_page.open {
            tracing::debug!(%source, "the marketplace arrived after its page closed, so it wasn't kept");
            return Vec::new();
        }
        match result {
            Ok(registry) => {
                for refused in &registry.refused {
                    tracing::warn!(%source, %refused, "the marketplace lists an entry Icebreak refused");
                }
                let installed = self.plugins_page().installed;
                if let Some(warning) = registry.warnings(&installed).into_iter().next() {
                    self.state.notice = Some(warning);
                }
                self.plugin_page.catalog = Catalog::Ready(Arc::clone(&registry.listings));
                self.plugin_page.read_at = std::time::Instant::now().checked_sub(registry.age());
                self.plugin_page.registry = Some(Arc::from(registry));
            }
            // Read again and it failed: the list keeps the copy it has, and an
            // update goes by that, as it would have without the second read.
            Err(error) if refreshed && self.plugin_page.registry.is_some() => {
                self.state.notice = Some(format!(
                    "The marketplace couldn't be read again ({error}), so this is the copy \
                     read earlier."
                ));
            }
            Err(error) => {
                self.plugin_page.catalog = Catalog::Failed(error);
                self.plugin_page.registry = None;
            }
        }
        let mut effects = Vec::new();
        for then in waiting {
            if let Then::One(plugin) = &then {
                self.plugin_page.progress.remove(plugin);
            }
            effects.extend(self.plugins_update_then(then));
        }
        effects
    }

    fn plugins_catalog_revisit(&mut self) -> Vec<AppEffect> {
        let old = self
            .plugin_page
            .read_at
            .is_some_and(|at| at.elapsed() > CATALOG_REVISIT);
        if self.plugin_page.open
            && self.plugin_page.registry.is_some()
            && old
            && self.plugins_catalog_refresh()
        {
            return vec![AppEffect::Plugin(crate::Effect::Page)];
        }
        Vec::new()
    }

    #[cfg(feature = "plugins")]
    fn plugin_icons(&mut self, urls: Vec<String>) -> Vec<String> {
        let Some(registry) = self.plugin_page.registry.clone() else {
            return urls;
        };
        let mut rest: Vec<String> = Vec::with_capacity(urls.len());
        for url in urls {
            if marketplace::icon_id(&url).is_none() {
                rest.push(url);
                continue;
            }
            if self.state.pictures.contains_key(&url) {
                continue;
            }
            let Some(bytes) = registry.icon(&url) else {
                continue;
            };
            let Some(picture) = icebreak_app_state::chat::decode_picture(
                &bytes,
                marketplace::ICON_SIDE,
                marketplace::ICON_SIDE,
            ) else {
                tracing::warn!(%url, "a marketplace icon isn't a picture this build can read");
                continue;
            };
            self.keep_picture(url, Arc::new(picture));
        }
        rest
    }
}
