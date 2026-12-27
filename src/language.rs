use crate::driver::Language;
impl Language {
    pub fn system() -> Self {
        Self::from_locales(
            ["LC_ALL", "LC_MESSAGES", "LANG"].map(|key| std::env::var(key).unwrap_or_default()),
        )
    }

    fn from_locales(locales: [impl AsRef<str>; 3]) -> Self {
        let locale = locales
            .iter()
            .map(AsRef::as_ref)
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let language = locale
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or_default();
        if language.eq_ignore_ascii_case("ru") {
            Self::Russian
        } else {
            Self::English
        }
    }

    pub fn text(self, english: &str) -> &str {
        static RU: std::sync::LazyLock<std::collections::HashMap<String, String>> =
            std::sync::LazyLock::new(|| {
                serde_json::from_str(include_str!("../locales/ru.json"))
                    .expect("invalid Russian translations")
            });
        match self {
            Self::English => english,
            Self::Russian => RU.get(english).map(String::as_str).unwrap_or(english),
        }
    }
    pub fn shortcut(self, value: &str) -> String {
        value
            .split('+')
            .map(|key| {
                let upper = key.trim().to_uppercase();
                for button in ["RMB", "MMB"] {
                    if upper == button || upper == Self::Russian.text(button) {
                        return self.text(button);
                    }
                }
                key
            })
            .collect::<Vec<_>>()
            .join("+")
    }
}

#[test]
fn message_locale_priority_and_fallback() {
    for (locales, expected) in [
        (["ru_RU.UTF-8", "en_US", "en"], Language::Russian),
        (["C", "ru", "ru"], Language::English),
        (["", "ru-RU", "en"], Language::Russian),
        (["", "", "ru"], Language::Russian),
        (["", "", "de_DE.UTF-8"], Language::English),
        (["", "", ""], Language::English),
    ] {
        assert!(Language::from_locales(locales) == expected, "{locales:?}");
    }
}

#[test]
fn legacy_settings_and_english_shortcuts() {
    use crate::driver::{Config, chord};
    let mut config: Config = serde_json::from_str("{}").unwrap();
    assert!(config.language == Language::system());
    assert!(config.show_tooltips && config.show_pen_position && config.show_grid);
    assert!(!config.pressure_percent);
    config.show_tooltips = false;
    config.show_pen_position = false;
    config.show_grid = false;
    config.pressure_percent = true;
    config.language = Language::English;
    let saved = serde_json::to_string(&config).unwrap();
    let loaded: Config = serde_json::from_str(&saved).unwrap();
    assert!(loaded == config);
    for en in ["Ctrl+RMB", "MMB", "LibreDraw"] {
        let ru = Language::Russian.shortcut(en);
        assert_eq!(loaded.language.shortcut(&ru), en);
        assert_eq!(chord(&ru), chord(en));
    }
    assert_ne!(Language::Russian.text("Button"), "Button");
}
