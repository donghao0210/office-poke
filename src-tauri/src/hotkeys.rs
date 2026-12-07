//! Global hotkeys: the quick picker, and pinned people (Shift = Come here).

use crate::app::AppState;
use crate::protocol::PokeKind;
use crate::settings::Settings;
use std::str::FromStr;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    OpenPicker,
    Poke { slug: String, kind: PokeKind },
}

pub fn parse(s: &str) -> Result<Shortcut, String> {
    Shortcut::from_str(s.trim()).map_err(|e| format!("\"{s}\" is not a valid hotkey: {e}"))
}

/// Every shortcut the settings ask for, with its action. Pinned hotkeys must
/// not use Shift themselves, because Shift+hotkey sends Come here.
pub fn plan(s: &Settings) -> Result<Vec<(Shortcut, Action)>, String> {
    let mut out: Vec<(Shortcut, Action)> = vec![];
    if !s.picker_hotkey.trim().is_empty() {
        out.push((parse(&s.picker_hotkey)?, Action::OpenPicker));
    }
    for p in &s.pinned {
        let Some(hk) = p.hotkey.as_deref().filter(|h| !h.trim().is_empty()) else {
            continue;
        };
        let base = parse(hk)?;
        if base.mods.contains(Modifiers::SHIFT) {
            return Err(format!(
                "Pinned hotkey \"{hk}\" can't use Shift: Shift+hotkey sends a Come here poke"
            ));
        }
        let shifted = Shortcut::new(Some(base.mods | Modifiers::SHIFT), base.key);
        out.push((
            base,
            Action::Poke {
                slug: p.slug.clone(),
                kind: PokeKind::Attention,
            },
        ));
        out.push((
            shifted,
            Action::Poke {
                slug: p.slug.clone(),
                kind: PokeKind::ComeHere,
            },
        ));
    }
    for (i, (a, _)) in out.iter().enumerate() {
        if out[..i].iter().any(|(b, _)| b.id() == a.id()) {
            return Err(format!("The hotkey {} is used twice", a.into_string()));
        }
    }
    Ok(out)
}

/// Replace all registered shortcuts with the current settings. Returns the
/// hotkeys the OS refused (usually taken by another app).
pub fn apply(app: &AppHandle) -> Vec<String> {
    let st = app.state::<AppState>();
    let s = st.settings();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut map = st.shortcuts.lock().unwrap();
    map.clear();
    let mut failed = vec![];
    match plan(&s) {
        Ok(list) => {
            for (sc, action) in list {
                if gs.register(sc).is_ok() {
                    map.insert(sc.id(), action);
                } else {
                    failed.push(sc.into_string());
                }
            }
        }
        Err(e) => failed.push(e),
    }
    failed
}

pub fn action_for(app: &AppHandle, sc: &Shortcut) -> Option<Action> {
    app.state::<AppState>()
        .shortcuts
        .lock()
        .unwrap()
        .get(&sc.id())
        .cloned()
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::settings::Pinned;

    #[test]
    fn default_picker_hotkey_parses() {
        let s = Settings::default();
        let plan = plan(&s).unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].1, Action::OpenPicker);
        assert!(plan[0].0.mods.contains(Modifiers::ALT | Modifiers::SHIFT));
    }

    #[test]
    fn pinned_hotkeys_get_a_shift_variant() {
        let mut s = Settings::default();
        s.pinned = vec![Pinned {
            slug: "amy".into(),
            hotkey: Some("Alt+Digit1".into()),
        }];
        let plan = plan(&s).unwrap();
        assert_eq!(plan.len(), 3);
        assert_eq!(
            plan[1].1,
            Action::Poke {
                slug: "amy".into(),
                kind: PokeKind::Attention
            }
        );
        assert_eq!(
            plan[2].1,
            Action::Poke {
                slug: "amy".into(),
                kind: PokeKind::ComeHere
            }
        );
        assert!(plan[2].0.mods.contains(Modifiers::SHIFT));
    }

    #[test]
    fn rejects_shift_in_pinned_and_duplicates() {
        let mut s = Settings::default();
        s.pinned = vec![Pinned {
            slug: "amy".into(),
            hotkey: Some("Alt+Shift+1".into()),
        }];
        assert!(plan(&s).unwrap_err().contains("Shift"));

        s.pinned = vec![
            Pinned {
                slug: "amy".into(),
                hotkey: Some("Alt+1".into()),
            },
            Pinned {
                slug: "bob".into(),
                hotkey: Some("Alt+1".into()),
            },
        ];
        assert!(plan(&s).unwrap_err().contains("twice"));

        // Alt+P pinned would make Shift+Alt+P, which is the picker.
        s.pinned = vec![Pinned {
            slug: "amy".into(),
            hotkey: Some("Alt+P".into()),
        }];
        assert!(plan(&s).unwrap_err().contains("twice"));

        s.pinned = vec![Pinned {
            slug: "amy".into(),
            hotkey: Some("Hyper+Nope".into()),
        }];
        assert!(plan(&s).is_err());
    }
}
