//! Automatic OS language detection (Russian or English) for Windows 11.

use std::sync::OnceLock;

#[cfg(target_os = "windows")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

static IS_RUSSIAN: OnceLock<bool> = OnceLock::new();

pub fn is_russian() -> bool {
    *IS_RUSSIAN.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            // PRIMARYLANGID(langid) = langid & 0x03FF; LANG_RUSSIAN = 0x19
            let lang_id = unsafe { GetUserDefaultUILanguage() };
            let primary = lang_id & 0x03FF;
            if primary != 0 {
                return primary == 0x19;
            }
        }
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|value| !value.is_empty())
            .is_some_and(|value| {
                value
                    .split(['.', '_', '-', '@'])
                    .next()
                    .is_some_and(|lang| lang.eq_ignore_ascii_case("ru"))
            })
    })
}

#[inline]
pub fn tr<'a>(ru: &'a str, en: &'a str) -> &'a str {
    if is_russian() { ru } else { en }
}
