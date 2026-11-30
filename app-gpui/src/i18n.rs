//! Key-based internationalization with runtime language packs.
//!
//! English phrases are the keys. Embedded packs cover `en` and `ja`; additional
//! languages are loaded from `<config>/locales/<code>.json` so shipping a new
//! language does not require a rebuild.
//!
//! ```json
//! { "name": "Deutsch", "nativeName": "Deutsch", "Connections": "Verbindungen" }
//! ```
//!
//! Missing keys fall back to English (the key itself), then to the key, so a
//! partially translated pack remains usable.

use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

const EMBEDDED_EN: &str = include_str!("../locales/en.json");
const EMBEDDED_JA: &str = include_str!("../locales/ja.json");

#[derive(Clone, Debug)]
pub struct Locale {
    pub code: String,
    pub name: String,
    pub native_name: String,
    messages: HashMap<String, String>,
}

impl Locale {
    fn get(&self, key: &str) -> Option<&str> {
        self.messages.get(key).map(String::as_str)
    }
}

#[derive(Clone, Debug, Default)]
pub struct I18n {
    locales: Vec<Locale>,
    current: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LocaleFile {
    Flat(HashMap<String, String>),
    Structured {
        name: Option<String>,
        #[serde(rename = "nativeName")]
        native_name: Option<String>,
        messages: Option<HashMap<String, String>>,
    },
}

impl I18n {
    pub fn load(preferred: &str) -> Self {
        let mut locales = Vec::new();
        if let Some(locale) = parse_locale("en", EMBEDDED_EN) {
            locales.push(locale);
        }
        if let Some(locale) = parse_locale("ja", EMBEDDED_JA) {
            locales.push(locale);
        }
        for (code, text) in external_locales() {
            if let Some(locale) = parse_locale(&code, &text) {
                if let Some(existing) = locales.iter_mut().find(|locale| locale.code == code) {
                    *existing = locale;
                } else {
                    locales.push(locale);
                }
            }
        }
        locales.sort_by(|a, b| {
            let rank = |code: &str| match code {
                "ja" => 0,
                "en" => 1,
                _ => 2,
            };
            rank(&a.code)
                .cmp(&rank(&b.code))
                .then_with(|| a.code.cmp(&b.code))
        });

        let system_code = sys_locale::get_locale()
            .unwrap_or_else(|| "en".to_string())
            .split(['-', '_'])
            .next()
            .unwrap_or("en")
            .to_string();
        let resolved = if preferred.is_empty() || preferred == "system" {
            if locales.iter().any(|locale| locale.code == system_code) {
                system_code
            } else {
                "en".to_string()
            }
        } else {
            preferred.to_string()
        };
        let resolved = if locales.iter().any(|locale| locale.code == resolved) {
            resolved
        } else {
            "en".to_string()
        };

        Self {
            locales,
            current: resolved,
        }
    }

    pub fn set_locale(&mut self, requested: &str) {
        let code = if requested == "system" {
            sys_locale::get_locale()
                .unwrap_or_else(|| "en".to_string())
                .split(['-', '_'])
                .next()
                .unwrap_or("en")
                .to_string()
        } else {
            requested.to_string()
        };
        if self.locales.iter().any(|locale| locale.code == code) {
            self.current = code;
        } else {
            self.current = "en".to_string();
        }
    }

    #[allow(dead_code)]
    pub fn current(&self) -> &str {
        &self.current
    }

    /// `(code, English name, native name)` for the settings selector.
    pub fn available(&self) -> Vec<(String, String, String)> {
        self.locales
            .iter()
            .map(|locale| {
                (
                    locale.code.clone(),
                    locale.name.clone(),
                    locale.native_name.clone(),
                )
            })
            .collect()
    }

    pub fn tr(&self, key: &str) -> String {
        if let Some(locale) = self
            .locales
            .iter()
            .find(|locale| locale.code == self.current)
        {
            if let Some(value) = locale.get(key) {
                return value.to_string();
            }
        }
        if let Some(english) = self.locales.iter().find(|locale| locale.code == "en") {
            if let Some(value) = english.get(key) {
                return value.to_string();
            }
        }
        key.to_string()
    }

    pub fn tr_args(&self, key: &str, args: &[(&str, String)]) -> String {
        let mut text = self.tr(key);
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }
}

fn parse_locale(code: &str, text: &str) -> Option<Locale> {
    let file: LocaleFile = serde_json::from_str(text).ok()?;
    let (name, native_name, messages) = match file {
        LocaleFile::Flat(messages) => {
            let name = messages
                .get("name")
                .cloned()
                .unwrap_or_else(|| code.to_string());
            let native_name = messages
                .get("nativeName")
                .cloned()
                .unwrap_or_else(|| name.clone());
            let mut filtered = messages;
            filtered.remove("name");
            filtered.remove("nativeName");
            (name, native_name, filtered)
        }
        LocaleFile::Structured {
            name,
            native_name,
            messages,
        } => {
            let name = name.unwrap_or_else(|| code.to_string());
            let native_name = native_name.unwrap_or_else(|| name.clone());
            (name, native_name, messages.unwrap_or_default())
        }
    };
    Some(Locale {
        code: code.to_string(),
        name,
        native_name,
        messages,
    })
}

fn external_locales() -> Vec<(String, String)> {
    let Some(dir) = locales_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                return None;
            }
            let code = path.file_stem()?.to_str()?.to_string();
            let text = std::fs::read_to_string(path).ok()?;
            Some((code, text))
        })
        .collect()
}

pub fn locales_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|path| path.join("com.flowingspdg.vmix-utility").join("locales"))
}

#[cfg(test)]
mod tests {
    use super::I18n;

    #[test]
    fn english_is_the_key_and_japanese_is_embedded() {
        let i18n = I18n::load("en");
        assert_eq!(i18n.tr("Connections"), "Connections");
        let i18n = I18n::load("ja");
        assert_eq!(i18n.current(), "ja");
    }

    #[test]
    fn unknown_keys_fall_back_to_the_key() {
        let i18n = I18n::load("ja");
        assert_eq!(i18n.tr("__missing__"), "__missing__");
    }

    #[test]
    fn placeholders_are_replaced() {
        let i18n = I18n::load("en");
        assert_eq!(
            i18n.tr_args("{count} inputs", &[("count", "12".to_string())]),
            "12 inputs"
        );
    }
}
