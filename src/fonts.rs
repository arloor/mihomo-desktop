use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gpui_kit::component::Theme;
#[cfg(target_os = "windows")]
use gpui_kit::TextRenderingMode;
use gpui_kit::{App, FontFallbacks, SharedString};

const WIN_UI_LATIN_CANDIDATES: &[&str] = &["Inter", "Segoe UI Variable Text", "Segoe UI"];
const OTHER_UI_LATIN_CANDIDATES: &[&str] = if cfg!(target_os = "macos") {
    &["Inter"]
} else {
    &["Inter", "Noto Sans"]
};

const HARMONY_CJK_CANDIDATES: &[&str] = &[
    "HarmonyOS Sans SC",
    "HarmonyOS SansSC",
    "鸿蒙黑体",
    "PingFang SC",
];

const WIN_SYSTEM_CJK_FALLBACKS: &[&str] = &[
    "HarmonyOS Sans SC",
    "HarmonyOS SansSC",
    "鸿蒙黑体",
    "PingFang SC",
    "MiSans",
    "Noto Sans SC",
    "Source Han Sans SC",
    "Microsoft YaHei UI",
    "微软雅黑 UI",
    "Microsoft YaHei",
];
const OTHER_SYSTEM_CJK_FALLBACKS: &[&str] = if cfg!(target_os = "macos") {
    &["PingFang SC"]
} else {
    &[
        "HarmonyOS Sans SC",
        "Noto Sans CJK SC",
        "Noto Sans SC",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
    ]
};

const WIN_MONO_FONT_CANDIDATES: &[&str] = &[
    "JetBrains Mono",
    "Cascadia Mono",
    "Cascadia Code",
    "Consolas",
];
const OTHER_MONO_FONT_CANDIDATES: &[&str] = if cfg!(target_os = "macos") {
    &["JetBrains Mono", "SF Mono", "Menlo", "Monaco"]
} else {
    &["JetBrains Mono", "Noto Sans Mono", "DejaVu Sans Mono"]
};

fn ui_latin_candidates(is_windows: bool) -> &'static [&'static str] {
    if is_windows {
        WIN_UI_LATIN_CANDIDATES
    } else {
        OTHER_UI_LATIN_CANDIDATES
    }
}

fn system_cjk_fallbacks(is_windows: bool) -> &'static [&'static str] {
    if is_windows {
        WIN_SYSTEM_CJK_FALLBACKS
    } else {
        OTHER_SYSTEM_CJK_FALLBACKS
    }
}

fn mono_font_candidates(is_windows: bool) -> &'static [&'static str] {
    if is_windows {
        WIN_MONO_FONT_CANDIDATES
    } else {
        OTHER_MONO_FONT_CANDIDATES
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedFonts {
    ui_family: Option<SharedString>,
    mono_family: Option<SharedString>,
    ui_fallbacks: Option<FontFallbacks>,
}

static UI_FONT_FALLBACKS: OnceLock<Option<FontFallbacks>> = OnceLock::new();

pub fn ui_font_fallbacks() -> Option<FontFallbacks> {
    UI_FONT_FALLBACKS.get().cloned().flatten()
}

/// Load bundled TTF/OTF fonts from the sibling `fonts/` directory (if present and not already
/// installed in the OS), apply the Tuka-aligned typography (`Inter` + `HarmonyOS Sans SC` +
/// `JetBrains Mono`) to both light and dark GPUI themes, and enable grayscale text smoothing
/// on Windows.
///
/// On macOS we keep native Apple typography and never load Windows bundled fonts into heap.
pub fn init(cx: &mut App) {
    let system_fonts = cx.text_system().all_font_names();
    let loaded = if cfg!(target_os = "macos") {
        0
    } else {
        load_bundled_fonts(cx, &system_fonts)
    };
    let all_fonts = if loaded > 0 {
        cx.text_system().all_font_names()
    } else {
        system_fonts.clone()
    };

    let resolved = resolve_fonts(&system_fonts, &all_fonts, cfg!(target_os = "windows"));
    let _ = UI_FONT_FALLBACKS.set(resolved.ui_fallbacks.clone());

    #[cfg(target_os = "windows")]
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);

    tracing::info!(
        loaded_bundled_fonts = loaded,
        ui_family = ?resolved.ui_family,
        mono_family = ?resolved.mono_family,
        has_fallbacks = resolved.ui_fallbacks.is_some(),
        "Initialized UI typography"
    );

    Theme::update(cx, |theme| {
        if let Some(family) = resolved.ui_family.as_ref() {
            theme.font_family = family.clone();
            for config in [&mut theme.light_theme, &mut theme.dark_theme] {
                std::rc::Rc::make_mut(config).font_family = Some(family.clone());
            }
        }
        if let Some(mono) = resolved.mono_family.as_ref() {
            theme.mono_font_family = mono.clone();
            for config in [&mut theme.light_theme, &mut theme.dark_theme] {
                std::rc::Rc::make_mut(config).mono_font_family = Some(mono.clone());
            }
        }
    });
}

fn candidate_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            dirs.push(exe_dir.join("fonts"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("installer").join("fonts"));
        dirs.push(cwd.join("assets").join("fonts"));
    }
    dirs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BundledFontFamily {
    Harmony,
    Inter,
    JetBrainsMono,
    Other,
}

fn classify_bundled_font(file_name: &str) -> BundledFontFamily {
    let lower = file_name.to_ascii_lowercase();
    if lower.starts_with("harmonyos") {
        BundledFontFamily::Harmony
    } else if lower.starts_with("inter") {
        BundledFontFamily::Inter
    } else if lower.starts_with("jetbrains") {
        BundledFontFamily::JetBrainsMono
    } else {
        BundledFontFamily::Other
    }
}

fn is_supported_font_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc") {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    // Skip ultra-light Inter weights so DirectWrite never maps regular UI text to thin digits.
    let lower = name.to_ascii_lowercase();
    !(lower.starts_with("inter-thin")
        || lower.starts_with("inter-extralight")
        || lower.starts_with("inter-light")
        || lower.starts_with("inter_18pt-thin")
        || lower.starts_with("inter_18pt-extralight")
        || lower.starts_with("inter_18pt-light"))
}

fn should_load_bundled_font_file(
    file_name: &str,
    system_fonts: &[String],
    has_bundled_harmony: bool,
    is_windows: bool,
) -> bool {
    let system_has_harmony = pick_font(HARMONY_CJK_CANDIDATES, system_fonts).is_some();
    let system_has_inter = pick_font(&["Inter"], system_fonts).is_some();
    let system_has_jbmono = pick_font(&["JetBrains Mono"], system_fonts).is_some();

    match classify_bundled_font(file_name) {
        BundledFontFamily::Harmony => !system_has_harmony,
        BundledFontFamily::Inter => {
            if system_has_inter {
                return false;
            }
            // On clean Windows without system HarmonyOS Sans SC, `resolve_fonts` uses bundled
            // HarmonyOS Sans SC directly as `ui_family` (since DirectWrite `FontFallbacks` only
            // searches `system_font_collection`), so bundled Inter TTFs would sit unused in memory.
            !(is_windows && !system_has_harmony && has_bundled_harmony)
        }
        BundledFontFamily::JetBrainsMono => !system_has_jbmono,
        BundledFontFamily::Other => true,
    }
}

fn load_bundled_fonts(cx: &App, system_fonts: &[String]) -> usize {
    let is_windows = cfg!(target_os = "windows");
    for dir in candidate_font_dirs() {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && is_supported_font_file(p))
            .collect();
        paths.sort();
        if paths.is_empty() {
            continue;
        }

        let has_bundled_harmony = paths.iter().any(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| classify_bundled_font(name) == BundledFontFamily::Harmony)
        });
        let total_candidates = paths.len();
        paths.retain(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|name| {
                should_load_bundled_font_file(name, system_fonts, has_bundled_harmony, is_windows)
            })
        });

        if paths.is_empty() {
            tracing::info!(
                dir = %dir.display(),
                skipped = total_candidates,
                "Skipped bundled fonts because matching system fonts are already installed"
            );
            return 0;
        }

        let mut blobs: Vec<Cow<'static, [u8]>> = Vec::with_capacity(paths.len());
        for path in paths {
            match std::fs::read(&path) {
                Ok(bytes) if !bytes.is_empty() => blobs.push(Cow::Owned(bytes)),
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(path = %path.display(), error = %err, "Failed to read bundled font");
                }
            }
        }
        let count = blobs.len();
        if count > 0 {
            if let Err(err) = cx.text_system().add_fonts(blobs) {
                tracing::warn!(dir = %dir.display(), error = %err, "Failed to register bundled fonts");
                return 0;
            }
            tracing::info!(
                dir = %dir.display(),
                count,
                skipped = total_candidates.saturating_sub(count),
                "Loaded required bundled fonts"
            );
            return count;
        }
    }
    0
}

fn pick_font(candidates: &[&str], available: &[String]) -> Option<SharedString> {
    candidates
        .iter()
        .find(|cand| available.iter().any(|name| name == *cand))
        .map(|name| SharedString::from(*name))
}

fn pick_fallbacks(candidates: &[&str], available: &[String]) -> Option<FontFallbacks> {
    let matched: Vec<String> = candidates
        .iter()
        .filter(|cand| available.iter().any(|name| name == **cand))
        .map(|name| (*name).to_string())
        .collect();
    if matched.is_empty() {
        None
    } else {
        Some(FontFallbacks::from_fonts(matched))
    }
}

fn resolve_fonts(
    system_fonts: &[String],
    all_fonts: &[String],
    is_windows: bool,
) -> ResolvedFonts {
    let mono_family = pick_font(mono_font_candidates(is_windows), all_fonts);

    if is_windows {
        // On Windows, GPUI DirectWrite looks up `FontFallbacks` only inside `system_font_collection`,
        // whereas primary `font_family` searches `custom_font_collection` (from `add_fonts`) first.
        // - If HarmonyOS Sans SC / PingFang SC is installed in the OS, use `Inter` + CJK fallback
        //   (exact Tuka typography).
        // - Otherwise, if HarmonyOS Sans SC is loaded from our bundled `fonts/`, use it directly as
        //   `font_family` so BOTH Latin and Chinese render cleanly from the bundled font without
        //   degrading Chinese to Microsoft YaHei.
        let system_has_preferred_cjk = pick_font(HARMONY_CJK_CANDIDATES, system_fonts).is_some();
        if system_has_preferred_cjk {
            let ui_family = pick_font(ui_latin_candidates(true), all_fonts);
            let ui_fallbacks = pick_fallbacks(system_cjk_fallbacks(true), system_fonts);
            return ResolvedFonts {
                ui_family,
                mono_family,
                ui_fallbacks,
            };
        }

        if let Some(bundled_harmony) = pick_font(HARMONY_CJK_CANDIDATES, all_fonts) {
            let ui_fallbacks = pick_fallbacks(
                &["Microsoft YaHei UI", "微软雅黑 UI", "Microsoft YaHei"],
                system_fonts,
            );
            return ResolvedFonts {
                ui_family: Some(bundled_harmony),
                mono_family,
                ui_fallbacks,
            };
        }

        let ui_family = pick_font(
            &[
                "Inter",
                "Segoe UI Variable Text",
                "Segoe UI",
                "Microsoft YaHei UI",
                "微软雅黑 UI",
                "Microsoft YaHei",
            ],
            all_fonts,
        );
        let ui_fallbacks = pick_fallbacks(system_cjk_fallbacks(true), system_fonts);
        return ResolvedFonts {
            ui_family,
            mono_family,
            ui_fallbacks,
        };
    }

    let ui_family = pick_font(ui_latin_candidates(false), all_fonts);
    let ui_fallbacks = pick_fallbacks(system_cjk_fallbacks(false), all_fonts);
    ResolvedFonts {
        ui_family,
        mono_family,
        ui_fallbacks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn windows_with_system_harmony_uses_inter_plus_harmony_fallback() {
        let sys = s(&["Segoe UI", "Microsoft YaHei UI", "鸿蒙黑体", "Inter"]);
        let all = s(&[
            "Segoe UI",
            "Microsoft YaHei UI",
            "鸿蒙黑体",
            "Inter",
            "JetBrains Mono",
        ]);
        let r = resolve_fonts(&sys, &all, true);
        assert_eq!(r.ui_family, Some("Inter".into()));
        assert_eq!(r.mono_family, Some("JetBrains Mono".into()));
        assert_eq!(
            r.ui_fallbacks,
            Some(FontFallbacks::from_fonts(s(&["鸿蒙黑体", "Microsoft YaHei UI"])))
        );
    }

    #[test]
    fn windows_clean_os_with_bundled_fonts_uses_bundled_harmony_directly() {
        let sys = s(&["Segoe UI", "Microsoft YaHei UI", "Consolas"]);
        let all = s(&[
            "Segoe UI",
            "Microsoft YaHei UI",
            "Consolas",
            "Inter",
            "HarmonyOS Sans SC",
            "JetBrains Mono",
        ]);
        let r = resolve_fonts(&sys, &all, true);
        assert_eq!(r.ui_family, Some("HarmonyOS Sans SC".into()));
        assert_eq!(r.mono_family, Some("JetBrains Mono".into()));
        assert_eq!(
            r.ui_fallbacks,
            Some(FontFallbacks::from_fonts(s(&["Microsoft YaHei UI"])))
        );
    }

    #[test]
    fn windows_without_any_custom_fonts_falls_back_gracefully() {
        let sys = s(&["Segoe UI", "Microsoft YaHei UI", "Consolas"]);
        let r = resolve_fonts(&sys, &sys, true);
        assert_eq!(r.ui_family, Some("Segoe UI".into()));
        assert_eq!(r.mono_family, Some("Consolas".into()));
        assert_eq!(
            r.ui_fallbacks,
            Some(FontFallbacks::from_fonts(s(&["Microsoft YaHei UI"])))
        );
    }

    #[test]
    fn bundled_font_filter_skips_system_installed_families() {
        let sys_all = s(&["Segoe UI", "Inter", "鸿蒙黑体", "JetBrains Mono"]);
        assert!(!should_load_bundled_font_file(
            "HarmonyOS_SansSC_Regular.ttf",
            &sys_all,
            true,
            true
        ));
        assert!(!should_load_bundled_font_file(
            "Inter-Regular.ttf",
            &sys_all,
            true,
            true
        ));
        assert!(!should_load_bundled_font_file(
            "JetBrainsMono-Regular.ttf",
            &sys_all,
            true,
            true
        ));

        // Clean Windows with bundled HarmonyOS Sans SC skips Inter (since HarmonyOS is primary)
        let sys_clean = s(&["Segoe UI", "Microsoft YaHei UI", "Consolas"]);
        assert!(should_load_bundled_font_file(
            "HarmonyOS_SansSC_Regular.ttf",
            &sys_clean,
            true,
            true
        ));
        assert!(!should_load_bundled_font_file(
            "Inter-Regular.ttf",
            &sys_clean,
            true,
            true
        ));
        assert!(should_load_bundled_font_file(
            "JetBrainsMono-Regular.ttf",
            &sys_clean,
            true,
            true
        ));

        // Windows with system HarmonyOS only still loads bundled Inter + JetBrains Mono
        let sys_harmony = s(&["Segoe UI", "HarmonyOS Sans SC", "Consolas"]);
        assert!(!should_load_bundled_font_file(
            "HarmonyOS_SansSC_Bold.ttf",
            &sys_harmony,
            true,
            true
        ));
        assert!(should_load_bundled_font_file(
            "Inter-Regular.ttf",
            &sys_harmony,
            true,
            true
        ));
        assert!(should_load_bundled_font_file(
            "JetBrainsMono-Regular.ttf",
            &sys_harmony,
            true,
            true
        ));
    }
}
