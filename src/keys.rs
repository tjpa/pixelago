//! The keyboard shortcuts: every command a key can run, its default key, and the keys chosen instead (Preferences,
//! Keymap; kept in the settings as `keys`, by the command's key, e.g. `"undo": "Ctrl+Z"`, or `""` for none).
//! Copy, cut and paste stay the system's own keys (they come as clipboard events), and the canvas's mouse actions
//! are fixed.

use std::collections::BTreeMap;
use std::sync::RwLock;

use egui::{InputState, Key, KeyboardShortcut, Modifiers};

/// A command a key can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    New,
    Close,
    Open,
    Save,
    NextTab,
    PrevTab,
    Prefs,
    Quit,
    Undo,
    Redo,
    Duplicate,
    SelectAll,
    Find,
    Delete,
    Bypass,
    Mute,
    Collapse,
    Group,
    Run,
    Fit,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Console,
    Fullscreen,
    Templates,
}

/// A command: what it is, its key in the settings, its group and name in the keymap, its default key (and a second
/// key that always works too), and whether it works natively only (a browser keeps that key).
pub struct Def {
    pub action: Action,
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub default: Option<KeyboardShortcut>,
    pub also: Option<KeyboardShortcut>,
    pub native_only: bool,
}

const fn k(m: Modifiers, key: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(m, key))
}
const CMD: Modifiers = Modifiers::COMMAND;
const CMD_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const NONE: Modifiers = Modifiers::NONE;

const fn def(
    action: Action,
    id: &'static str,
    group: &'static str,
    name: &'static str,
    default: Option<KeyboardShortcut>,
) -> Def {
    Def {
        action,
        id,
        group,
        name,
        default,
        also: None,
        native_only: false,
    }
}

/// Every command, in the keymap's order.
pub const DEFS: [Def; 26] = [
    Def {
        native_only: true,
        ..def(Action::New, "new", "File", "New workflow", k(CMD, Key::N))
    },
    Def {
        native_only: true,
        ..def(Action::Close, "close", "File", "Close workflow", k(CMD, Key::W))
    },
    def(Action::Open, "open", "File", "Open", k(CMD, Key::O)),
    def(Action::Templates, "templates", "File", "Templates", k(NONE, Key::T)),
    def(Action::Save, "save", "File", "Save", k(CMD, Key::S)),
    Def {
        native_only: true,
        ..def(Action::NextTab, "next_tab", "File", "Next workflow", k(CMD, Key::Tab))
    },
    Def {
        native_only: true,
        ..def(
            Action::PrevTab,
            "prev_tab",
            "File",
            "Previous workflow",
            k(CMD_SHIFT, Key::Tab),
        )
    },
    def(Action::Prefs, "prefs", "File", "Preferences", k(CMD, Key::Comma)),
    Def {
        native_only: true,
        ..def(Action::Quit, "quit", "File", "Quit", k(CMD, Key::Q))
    },
    def(Action::Undo, "undo", "Edit", "Undo", k(CMD, Key::Z)),
    Def {
        also: k(CMD, Key::Y),
        ..def(Action::Redo, "redo", "Edit", "Redo", k(CMD_SHIFT, Key::Z))
    },
    def(Action::Duplicate, "duplicate", "Edit", "Duplicate", k(CMD, Key::D)),
    def(Action::SelectAll, "select_all", "Edit", "Select all", k(CMD, Key::A)),
    def(Action::Find, "find", "Edit", "Find a node", k(CMD, Key::F)),
    Def {
        also: k(NONE, Key::Backspace),
        ..def(
            Action::Delete,
            "delete",
            "Edit",
            "Remove the selection",
            k(NONE, Key::Delete),
        )
    },
    def(Action::Bypass, "bypass", "Edit", "Bypass", k(CMD, Key::B)),
    def(Action::Mute, "mute", "Edit", "Mute", k(CMD, Key::M)),
    def(
        Action::Collapse,
        "collapse",
        "Edit",
        "Collapse",
        k(Modifiers::ALT, Key::C),
    ),
    def(Action::Group, "group", "Edit", "Group the selection", k(CMD, Key::G)),
    def(Action::Run, "run", "Run", "Run", k(CMD, Key::Enter)),
    def(Action::Fit, "fit", "View", "Fit the workflow", k(NONE, Key::F)),
    def(Action::ZoomIn, "zoom_in", "View", "Zoom in", None),
    def(Action::ZoomOut, "zoom_out", "View", "Zoom out", None),
    def(Action::ZoomReset, "zoom_reset", "View", "Zoom to 100%", None),
    def(Action::Console, "console", "View", "Console", k(CMD, Key::Backtick)),
    // (a browser keeps F11; Shift+F works there too)
    Def {
        also: k(Modifiers::SHIFT, Key::F),
        ..def(
            Action::Fullscreen,
            "fullscreen",
            "View",
            "Fullscreen",
            k(NONE, Key::F11),
        )
    },
];

/// The commands' groups, in order.
pub const GROUPS: [&str; 4] = ["File", "Edit", "Run", "View"];

pub fn def_of(a: Action) -> &'static Def {
    DEFS.iter()
        .find(|d| d.action == a)
        .expect("every action has a definition")
}

/// The keys chosen instead of the defaults, by command (None: no key).
static CHOSEN: RwLock<BTreeMap<Action, Option<KeyboardShortcut>>> = RwLock::new(BTreeMap::new());

/// Takes the keys chosen from the settings (unknown commands and keys are left out).
pub fn load(chosen: &BTreeMap<String, String>) {
    let mut m = BTreeMap::new();
    for d in &DEFS {
        if let Some(s) = chosen.get(d.id) {
            if s.is_empty() {
                m.insert(d.action, None);
            } else if let Some(sc) = parse(s) {
                m.insert(d.action, Some(sc));
            }
        }
    }
    if let Ok(mut c) = CHOSEN.write() {
        *c = m;
    }
}

/// A command's key now: the one chosen, else its default.
pub fn shortcut(a: Action) -> Option<KeyboardShortcut> {
    if let Some(c) = CHOSEN.read().ok().and_then(|c| c.get(&a).copied()) {
        return c;
    }
    def_of(a).default
}

/// While a new key is being chosen (Preferences, Keymap), no key runs a command.
static CAPTURING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_capturing(on: bool) {
    CAPTURING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether holding Space is free to pan the canvas: no command has Space for its key, and no key is being chosen.
pub fn space_free() -> bool {
    !CAPTURING.load(std::sync::atomic::Ordering::Relaxed)
        && !DEFS
            .iter()
            .any(|d| shortcut(d.action).is_some_and(|sc| sc.logical_key == Key::Space))
}

/// Whether a command's key was pressed this frame (exactly: no other modifiers), and takes the key press so nothing
/// else acts on it.
pub fn pressed(i: &mut InputState, a: Action) -> bool {
    if CAPTURING.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let d = def_of(a);
    let mut keys = vec![];
    keys.extend(shortcut(a));
    // (the second key works while the first is the default)
    if shortcut(a) == d.default {
        keys.extend(d.also);
    }
    keys.into_iter().any(|sc| take(i, sc))
}

fn take(i: &mut InputState, sc: KeyboardShortcut) -> bool {
    let at = i.events.iter().position(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == sc.logical_key && same(*modifiers, sc.modifiers)));
    match at {
        Some(k) => {
            i.events.remove(k);
            true
        }
        None => false,
    }
}

/// The same modifiers: Ctrl (or Cmd), Shift and Alt each held or not alike.
fn same(a: Modifiers, b: Modifiers) -> bool {
    a.command == b.command && a.shift == b.shift && a.alt == b.alt
}

/// A key as written: "Ctrl+Shift+Z", "Delete", "F" ("" for none).
pub fn format(sc: Option<KeyboardShortcut>) -> String {
    let Some(sc) = sc else { return String::new() };
    let mut s = String::new();
    if sc.modifiers.command {
        s.push_str(if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" });
    }
    if sc.modifiers.alt {
        s.push_str("Alt+");
    }
    if sc.modifiers.shift {
        s.push_str("Shift+");
    }
    s.push_str(sc.logical_key.symbol_or_name());
    s
}

/// A key's label for a menu or a tooltip: as written, or "" for none. In a browser, a default the browser keeps (F11)
/// is labelled with the second key, which works there.
pub fn label(a: Action) -> String {
    let d = def_of(a);
    let sc = shortcut(a);
    if cfg!(target_arch = "wasm32") && sc == d.default && sc.is_some_and(|k| k.logical_key == Key::F11) {
        return format(d.also.or(sc));
    }
    format(sc)
}

/// A key from its written form ("Ctrl+Shift+Z"; Cmd is Ctrl).
pub fn parse(s: &str) -> Option<KeyboardShortcut> {
    let mut m = Modifiers::NONE;
    // the key is what follows the last "+"; "+" as the key itself is written last too ("+", "Ctrl++"), and is then
    // what the text ends with, after the "+" that ends its modifiers
    let (mods, key) = match s.strip_suffix('+') {
        Some("") => ("", Key::Plus),
        Some(rest) => (rest.strip_suffix('+').filter(|m| !m.is_empty())?, Key::Plus),
        None => match s.rsplit_once('+') {
            Some((mods, key)) => (Some(mods).filter(|m| !m.is_empty())?, Key::from_name(key.trim())?),
            None => ("", Key::from_name(s.trim())?),
        },
    };
    for p in mods.split('+').filter(|_| !mods.is_empty()) {
        match p.trim().to_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => m = m.plus(Modifiers::COMMAND),
            "shift" => m = m.plus(Modifiers::SHIFT),
            "alt" | "option" => m = m.plus(Modifiers::ALT),
            _ => return None,
        }
    }
    Some(KeyboardShortcut::new(m, key))
}

/// The commands whose keys are the same as another's: each with the other's name.
pub fn clashes() -> BTreeMap<Action, &'static str> {
    let mut out = BTreeMap::new();
    for a in &DEFS {
        let Some(ka) = shortcut(a.action) else { continue };
        for b in DEFS.iter().filter(|b| b.action != a.action) {
            if shortcut(b.action).is_some_and(|kb| kb.logical_key == ka.logical_key && same(kb.modifiers, ka.modifiers))
            {
                out.insert(a.action, b.name);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_and_read_back() {
        for d in &DEFS {
            if let Some(sc) = d.default {
                let s = format(Some(sc));
                assert_eq!(parse(&s), Some(sc), "{s}");
            }
        }
        assert_eq!(parse("Ctrl+Shift+Z"), Some(KeyboardShortcut::new(CMD_SHIFT, Key::Z)));
        assert_eq!(parse("Bogus+Z"), None);
        // "+" as the key: written with egui's symbol for it, and read back, with or without modifiers
        for m in [Modifiers::NONE, Modifiers::COMMAND, CMD_SHIFT, Modifiers::ALT] {
            let sc = KeyboardShortcut::new(m, Key::Plus);
            let s = format(Some(sc));
            assert!(s.ends_with('+'), "{s}");
            assert_eq!(parse(&s), Some(sc), "{s}");
        }
        for bad in ["", "Ctrl+", "++", "Ctrl+++", "+Z", "Ctrl++Z"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        assert!(clashes().is_empty(), "the defaults do not clash");
    }
}
