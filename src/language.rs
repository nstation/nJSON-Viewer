#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Japanese,
    English,
}

impl Language {
    #[cfg(windows)]
    pub fn system() -> Self {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
        use windows_sys::Win32::System::SystemServices::LANG_JAPANESE;

        // SAFETY: This function takes no arguments and has no caller preconditions.
        let language_id = unsafe { GetUserDefaultUILanguage() };
        // A Windows LANGID stores the primary language in its low 10 bits.
        if u32::from(language_id & 0x03ff) == LANG_JAPANESE {
            Self::Japanese
        } else {
            Self::English
        }
    }

    #[cfg(target_os = "macos")]
    pub fn system() -> Self {
        use objc2_foundation::NSLocale;

        NSLocale::preferredLanguages()
            .firstObject()
            .map_or(Self::English, |locale| {
                Self::from_locale(&locale.to_string())
            })
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn system() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|locale| !locale.is_empty())
            .map_or(Self::English, |locale| Self::from_locale(&locale))
    }

    #[cfg(any(not(windows), test))]
    fn from_locale(locale: &str) -> Self {
        match locale.split(['-', '_', '.', '@']).next() {
            Some(code) if code.eq_ignore_ascii_case("ja") => Self::Japanese,
            _ => Self::English,
        }
    }

    pub fn text<'a>(self, japanese: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::Japanese => japanese,
            Self::English => english,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Language;

    #[test]
    fn selects_japanese_only_for_japanese_locales() {
        for locale in ["ja", "ja-JP", "ja_JP.UTF-8", "JA-JP"] {
            assert_eq!(
                Language::from_locale(locale),
                Language::Japanese,
                "{locale}"
            );
        }
        for locale in ["en-JP", "fr-FR", "zh-Hans", "C.UTF-8", ""] {
            assert_eq!(Language::from_locale(locale), Language::English, "{locale}");
        }
    }
}
