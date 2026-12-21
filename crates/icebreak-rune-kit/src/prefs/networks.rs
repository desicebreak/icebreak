//! A network's settings (`Network::settings`), kept in `layout.toml` under
//! its own table, `[networks.<id>]`, by each setting's key, and applied as
//! Icebreak starts.

use icebreak_model::network::Network;
use icebreak_protocol::backend::{SettingKind, SettingSpec, SettingValue};
use toml::{Table, Value};

use super::Prefs;

/// `spec`'s value in the `[networks]` table `saved`, if it reads as a
/// value of its kind.
fn read(saved: Option<&Value>, network: Network, spec: &SettingSpec) -> Option<SettingValue> {
    let saved = saved?.get(network.info().id)?.get(spec.key)?;
    let value = match spec.kind {
        SettingKind::Toggle { .. } => SettingValue::Toggle(saved.as_bool()?),
        SettingKind::Text { .. } => SettingValue::Text(saved.as_str()?.to_owned()),
        SettingKind::Choice { .. } => {
            SettingValue::Choice(usize::try_from(saved.as_integer()?).ok()?)
        }
    };
    spec.kind.accepts(&value).then_some(value)
}

impl Prefs {
    /// What the person set `spec` to for `network`, or its default.
    pub fn network_setting(&self, network: Network, spec: &SettingSpec) -> SettingValue {
        read(self.raw.get("networks"), network, spec).unwrap_or_else(|| spec.kind.default_value())
    }

    /// Whether `spec` isn't what it was when Icebreak started, for a
    /// setting that takes effect only then.
    pub fn network_setting_needs_restart(&self, network: Network, spec: &SettingSpec) -> bool {
        let started = read(self.networks_at_start.as_ref(), network, spec)
            .unwrap_or_else(|| spec.kind.default_value());
        spec.restart && started != self.network_setting(network, spec)
    }

    /// Keeps `value` for `key` of `network`.
    pub fn set_network_setting(&mut self, network: Network, key: &str, value: &SettingValue) {
        let value = match value {
            SettingValue::Toggle(on) => Value::Boolean(*on),
            SettingValue::Text(text) => Value::String(text.clone()),
            SettingValue::Choice(at) => Value::Integer(*at as i64),
        };
        fn table(value: &mut Value) -> &mut Table {
            if !value.is_table() {
                *value = Value::Table(Table::new());
            }
            value.as_table_mut().expect("made a table just above")
        }
        let all = self
            .raw
            .entry("networks")
            .or_insert_with(|| Value::Table(Table::new()));
        let own = table(all)
            .entry(network.info().id)
            .or_insert_with(|| Value::Table(Table::new()));
        table(own).insert(key.to_owned(), value);
        self.save();
    }

    /// Hands each network the settings the person kept for it, before
    /// anything connects. One it can't use is left out, and said in the
    /// log.
    pub fn apply_network_settings(&self) {
        let taps = icebreak_app_state::state::network_taps();
        for info in taps.networks {
            let network = Network::of_info(info);
            for spec in (taps.settings)(network) {
                let Some(value) = read(self.raw.get("networks"), network, spec) else {
                    continue;
                };
                if let Err(error) = (taps.apply_setting)(network, spec.key, &value) {
                    tracing::warn!(network = info.id, key = spec.key, %error, "a saved network setting can't be applied");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SPECS: [SettingSpec; 2] = [
        SettingSpec {
            key: "on",
            label: "",
            help: "",
            kind: SettingKind::Toggle { default: false },
            restart: false,
        },
        SettingSpec {
            key: "proxy",
            label: "",
            help: "",
            kind: SettingKind::Text { placeholder: "" },
            restart: true,
        },
    ];

    #[test]
    fn a_network_setting_is_kept_in_its_networks_table() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = Prefs::load(dir.path());
        let net = Network::Discord;
        assert_eq!(
            prefs.network_setting(net, &SPECS[0]),
            SettingValue::Toggle(false)
        );
        prefs.set_network_setting(net, "on", &SettingValue::Toggle(true));
        prefs.set_network_setting(net, "proxy", &SettingValue::Text("socks5://a:1".into()));
        assert!(prefs.network_setting_needs_restart(net, &SPECS[1]));
        assert!(!prefs.network_setting_needs_restart(net, &SPECS[0]));

        let file =
            std::fs::read_to_string(dir.path().join(icebreak_core::layout_file::LAYOUT)).unwrap();
        assert!(file.contains("[networks.discord]"), "{file}");

        let again = Prefs::load(dir.path());
        assert_eq!(
            again.network_setting(net, &SPECS[0]),
            SettingValue::Toggle(true)
        );
        assert_eq!(
            again.network_setting(net, &SPECS[1]),
            SettingValue::Text("socks5://a:1".into())
        );
        assert!(
            !again.network_setting_needs_restart(net, &SPECS[1]),
            "started with it"
        );
    }
}
