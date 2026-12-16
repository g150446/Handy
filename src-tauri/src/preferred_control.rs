//! Preferred control mode: Desktop Control vs Harbor Control.
//!
//! Drives BLE double-tap / shortcut toggle and local voice mode-switch phrases.

use tauri::AppHandle;

use crate::settings::{self, PreferredControlMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeSwitchIntent {
    Harbor,
    Desktop,
    Normal,
    /// Whichever surface `preferred_control_mode` names.
    Preferred,
}

/// Persist which control surface BLE / preferred shortcut should toggle.
pub fn set_preferred(app: &AppHandle, mode: PreferredControlMode) {
    let mut settings = settings::get_settings(app);
    if settings.preferred_control_mode == mode {
        return;
    }
    settings.preferred_control_mode = mode;
    settings::write_settings(app, settings);
    log::info!("preferred_control_mode set to {:?}", mode);
}

pub fn get_preferred(app: &AppHandle) -> PreferredControlMode {
    settings::get_settings(app).preferred_control_mode
}

/// Toggle the user-preferred control surface (Harbor or Desktop).
/// On deactivate, shows the normal-input overlay.
pub fn toggle_preferred(app: &AppHandle) -> Result<(), String> {
    match get_preferred(app) {
        PreferredControlMode::Harbor => {
            let snapshot = crate::harbor_control::toggle(app)?;
            log::info!(
                "Preferred Harbor Control toggled: active={} paired={}",
                snapshot.active,
                snapshot.paired
            );
            if !snapshot.active {
                crate::overlay::show_normal_input_overlay(app);
            }
            Ok(())
        }
        PreferredControlMode::Desktop => {
            let snapshot = crate::control::toggle_mode(app)?;
            log::info!(
                "Preferred Desktop Control toggled: active={}",
                snapshot.active
            );
            if !snapshot.active {
                crate::overlay::show_normal_input_overlay(app);
            }
            Ok(())
        }
    }
}

/// Switch into Harbor Control and remember it as preferred.
pub fn activate_harbor(app: &AppHandle) -> Result<(), String> {
    set_preferred(app, PreferredControlMode::Harbor);
    let _ = crate::control::deactivate_mode(app);
    crate::harbor_control::begin_session(app)?;
    Ok(())
}

/// Switch into Desktop Control and remember it as preferred.
pub fn activate_desktop(app: &AppHandle) -> Result<(), String> {
    set_preferred(app, PreferredControlMode::Desktop);
    let _ = crate::harbor_control::deactivate(app);
    crate::control::set_mode_active(app, true)?;
    Ok(())
}

/// Switch back to normal input (both control surfaces off). Does not change preferred.
pub fn activate_normal(app: &AppHandle) -> Result<(), String> {
    let _ = crate::harbor_control::deactivate(app);
    let _ = crate::control::deactivate_mode(app);
    crate::overlay::show_normal_input_overlay(app);
    Ok(())
}

/// Normalize transcript for phrase matching.
fn normalize_phrase(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '。' | '、' | '，' | ',' | '.' | '!' | '？' | '?' | '：' | ':' | '；' | ';'
                )
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

// Longer / more specific phrases first.
const HARBOR: &[&str] = &[
    "terminalharbor",
    "terminalharborcontrol",
    "harborcontrol",
    "harbormode",
    "switchtoharbor",
    "gotoharbor",
    "openharbor",
    "ターミナルハーバー",
    "ハーバーコントロール",
    "ハーバーモード",
    "ハーバーに切替",
    "ハーバーに切り替え",
    "ハーバーへ",
    "ハーバー",
    "harbor",
];
const DESKTOP: &[&str] = &[
    "desktopcontrol",
    "desktopmode",
    "desktopcontrolmode",
    "switchtodesktop",
    "gotodesktop",
    "agentcontrol",
    "agentmode",
    "デスクトップ操作モード",
    "デスクトップコントロール",
    "デスクトップ操作",
    "デスクトップモード",
    "デスクトップに切替",
    "デスクトップに切り替え",
    "デスクトップへ",
    "デスクトップ",
    "desktop",
];
const NORMAL: &[&str] = &[
    "normalinput",
    "normalmode",
    "exitcontrol",
    "exitmode",
    "通常入力モード",
    "通常入力",
    "通常モード",
    "モード終了",
    "コントロール終了",
    "終了",
    "normal",
];
/// The user's preferred control surface (Harbor or Desktop).
const PREFERRED: &[&str] = &["コントロールモード", "controlmode"];
/// Bare words that name the preferred surface only as a whole utterance.
const PREFERRED_STRICT_ONLY: &[&str] = &["コントロール", "control"];

/// Trailing "switch to it" wording accepted by [`match_mode_switch_command`].
/// Longer variants first; at most one is stripped.
const SWITCH_SUFFIXES: &[&str] = &[
    "に切り替えてください",
    "に切り替えて",
    "に切り替える",
    "に切り替え",
    "に切りかえて",
    "に切りかえ",
    "へ切り替えて",
    "へ切り替え",
    "に切替",
    "にしてください",
    "にして",
    "にする",
    "に変更",
    "に移行",
    "を開始",
    "開始",
    "をオン",
    "オン",
    "please",
    "on",
];
const SWITCH_PREFIXES: &[&str] = &["switchto", "goto", "enter", "start"];

/// Detect local mode-switch voice intents (no LLM).
///
/// Loose matching for use inside a control mode, where the utterance is a
/// command anyway. Normal dictation uses [`match_mode_switch_command`].
pub fn match_mode_switch_intent(text: &str) -> Option<ModeSwitchIntent> {
    let n = normalize_phrase(text);
    if n.is_empty() {
        return None;
    }

    for p in HARBOR {
        if n.contains(p) {
            return Some(ModeSwitchIntent::Harbor);
        }
    }
    for p in DESKTOP {
        if n.contains(p) {
            return Some(ModeSwitchIntent::Desktop);
        }
    }
    for p in NORMAL {
        if n.contains(p) {
            // Require short utterances for vague words like 終了 / normal
            if *p == "終了" || *p == "normal" {
                if n == *p || n.ends_with(p) && n.chars().count() <= p.chars().count() + 4 {
                    return Some(ModeSwitchIntent::Normal);
                }
                continue;
            }
            return Some(ModeSwitchIntent::Normal);
        }
    }
    for p in PREFERRED {
        if n.contains(p) {
            return Some(ModeSwitchIntent::Preferred);
        }
    }
    None
}

/// Detect a spoken command to enter a control mode during normal dictation,
/// such as 「コントロールモードに切り替え」.
///
/// Strict: after dropping one "switch to" prefix/suffix the whole utterance
/// must be a mode name, so ordinary sentences that merely mention
/// 「デスクトップ」 are still pasted. Never returns `Normal`.
pub fn match_mode_switch_command(text: &str) -> Option<ModeSwitchIntent> {
    let n = normalize_phrase(text);
    let n = SWITCH_PREFIXES
        .iter()
        .find_map(|p| n.strip_prefix(p).filter(|rest| !rest.is_empty()))
        .unwrap_or(&n);
    let n = SWITCH_SUFFIXES
        .iter()
        .find_map(|s| n.strip_suffix(s).filter(|rest| !rest.is_empty()))
        .unwrap_or(n);
    if n.is_empty() {
        return None;
    }

    if HARBOR.contains(&n) {
        Some(ModeSwitchIntent::Harbor)
    } else if DESKTOP.contains(&n) {
        Some(ModeSwitchIntent::Desktop)
    } else if PREFERRED.contains(&n) || PREFERRED_STRICT_ONLY.contains(&n) {
        Some(ModeSwitchIntent::Preferred)
    } else {
        None
    }
}

/// Apply a detected mode-switch intent. Returns true if handled.
pub fn apply_mode_switch_intent(app: &AppHandle, intent: ModeSwitchIntent) -> Result<bool, String> {
    match intent {
        ModeSwitchIntent::Harbor => {
            log::info!("Voice mode switch → Harbor Control");
            activate_harbor(app)?;
            Ok(true)
        }
        ModeSwitchIntent::Desktop => {
            log::info!("Voice mode switch → Desktop Control");
            activate_desktop(app)?;
            Ok(true)
        }
        ModeSwitchIntent::Normal => {
            log::info!("Voice mode switch → normal input");
            activate_normal(app)?;
            Ok(true)
        }
        ModeSwitchIntent::Preferred => {
            apply_mode_switch_intent(app, resolve_preferred(app, ModeSwitchIntent::Preferred))
        }
    }
}

/// Map `Preferred` to the concrete Harbor / Desktop intent; other intents pass through.
pub fn resolve_preferred(app: &AppHandle, intent: ModeSwitchIntent) -> ModeSwitchIntent {
    match (intent, get_preferred(app)) {
        (ModeSwitchIntent::Preferred, PreferredControlMode::Harbor) => ModeSwitchIntent::Harbor,
        (ModeSwitchIntent::Preferred, PreferredControlMode::Desktop) => ModeSwitchIntent::Desktop,
        (other, _) => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_harbor_phrases() {
        assert_eq!(
            match_mode_switch_intent("ハーバーモード"),
            Some(ModeSwitchIntent::Harbor)
        );
        assert_eq!(
            match_mode_switch_intent("harbor mode"),
            Some(ModeSwitchIntent::Harbor)
        );
        assert_eq!(
            match_mode_switch_intent("ターミナルハーバー"),
            Some(ModeSwitchIntent::Harbor)
        );
    }

    #[test]
    fn matches_desktop_phrases() {
        assert_eq!(
            match_mode_switch_intent("デスクトップ操作"),
            Some(ModeSwitchIntent::Desktop)
        );
        assert_eq!(
            match_mode_switch_intent("desktop control"),
            Some(ModeSwitchIntent::Desktop)
        );
    }

    #[test]
    fn matches_switch_commands_strictly() {
        assert_eq!(
            match_mode_switch_command("コントロールモードに切り替え"),
            Some(ModeSwitchIntent::Preferred)
        );
        assert_eq!(
            match_mode_switch_command("コントロールモードに切り替えて。"),
            Some(ModeSwitchIntent::Preferred)
        );
        assert_eq!(
            match_mode_switch_command("ハーバーモードに切り替えて"),
            Some(ModeSwitchIntent::Harbor)
        );
        assert_eq!(
            match_mode_switch_command("デスクトップ操作"),
            Some(ModeSwitchIntent::Desktop)
        );
        assert_eq!(
            match_mode_switch_command("Switch to control mode."),
            Some(ModeSwitchIntent::Preferred)
        );
        assert_eq!(
            match_mode_switch_command("デスクトップにファイルを保存して"),
            None
        );
        assert_eq!(match_mode_switch_command("コントロールキーを押して"), None);
        assert_eq!(match_mode_switch_command("通常モード"), None);
        assert_eq!(match_mode_switch_command("オン"), None);
    }

    #[test]
    fn loose_match_keeps_exit_over_preferred() {
        assert_eq!(
            match_mode_switch_intent("コントロールモード終了"),
            Some(ModeSwitchIntent::Normal)
        );
        assert_eq!(
            match_mode_switch_intent("コントロールモードに切り替え"),
            Some(ModeSwitchIntent::Preferred)
        );
    }

    #[test]
    fn ignores_unrelated() {
        assert_eq!(match_mode_switch_intent("クロードの方"), None);
        assert_eq!(match_mode_switch_intent("undo the last paste"), None);
    }
}
