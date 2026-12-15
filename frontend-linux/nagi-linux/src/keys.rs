//! Fcitx5 / XKB のキーイベント → プロトコルの `KeyEvent`。
//!
//! Fcitx5・IBus ともキーシンボルは XKB のものなので、keysym はそのまま渡し、
//! 修飾キー状態の変換と `text`（印字可能文字）の補完だけを行う。

use nagi_protocol::key::keysym;
use nagi_protocol::{KeyEvent, KeyKind, Modifiers};

/// 修飾キー状態のビット（Fcitx5 の `KeyState` と X11 の修飾マスクは同じ値）
pub mod state {
    pub const SHIFT: u32 = 1 << 0;
    pub const CAPS_LOCK: u32 = 1 << 1;
    pub const CTRL: u32 = 1 << 2;
    pub const ALT: u32 = 1 << 3;
    pub const SUPER: u32 = 1 << 6;
}

const UNICODE_KEYSYM_BASE: u32 = 0x0100_0000;

/// フロントから届いた生のキー
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawKey {
    pub keysym: u32,
    pub keycode: u32,
    /// 修飾キー状態（`state::*` の OR）
    pub state: u32,
    pub release: bool,
}

/// 状態ビット → `Modifiers`
pub fn modifiers_from_state(s: u32) -> Modifiers {
    Modifiers {
        shift: s & state::SHIFT != 0,
        ctrl: s & state::CTRL != 0,
        alt: s & state::ALT != 0,
        meta: s & state::SUPER != 0,
        caps_lock: s & state::CAPS_LOCK != 0,
    }
}

/// 修飾キー自身の keysym が立てる状態ビット（Caps Lock はトグルなので 0）
fn modifier_bit(sym: u32) -> Option<u32> {
    match sym {
        keysym::SHIFT_L | keysym::SHIFT_R => Some(state::SHIFT),
        keysym::CONTROL_L | keysym::CONTROL_R => Some(state::CTRL),
        keysym::ALT_L | keysym::ALT_R => Some(state::ALT),
        keysym::SUPER_L | keysym::SUPER_R => Some(state::SUPER),
        keysym::CAPS_LOCK => Some(0),
        _ => None,
    }
}

/// keysym → 入力される文字。テンキーと Latin-1・Unicode keysym を扱い、制御文字は `None`
pub fn char_for_keysym(sym: u32) -> Option<char> {
    let cp = match sym {
        0x20..=0x7e | 0xa0..=0xff => sym,
        0xffb0..=0xffb9 => u32::from(b'0') + (sym - 0xffb0),
        0xffaa => u32::from(b'*'),
        0xffab => u32::from(b'+'),
        0xffac => u32::from(b','),
        0xffad => u32::from(b'-'),
        0xffae => u32::from(b'.'),
        0xffaf => u32::from(b'/'),
        0x0100_0100..=0x0110_ffff => sym - UNICODE_KEYSYM_BASE,
        _ => return None,
    };
    char::from_u32(cp).filter(|c| !c.is_control())
}

/// 正規化できないイベント（修飾キー以外の離上）は `None`。その場合フロントは素通しする
pub fn normalize(raw: &RawKey) -> Option<KeyEvent> {
    if let Some(bit) = modifier_bit(raw.keysym) {
        // 修飾キーは押下・離上とも flags_changed。状態は変化後のもの
        let after = if raw.release {
            raw.state & !bit
        } else {
            raw.state | bit
        };
        return Some(KeyEvent {
            keysym: raw.keysym,
            keycode: raw.keycode,
            text: String::new(),
            modifiers: modifiers_from_state(after),
            kind: KeyKind::FlagsChanged,
        });
    }
    if raw.release {
        return None;
    }
    let modifiers = modifiers_from_state(raw.state);
    // Ctrl / Super を伴うときは text を空にする（core の `parse_key` と同じ規約）。
    // AltGr は Ctrl+Alt ではなく別の修飾として届くため、Ctrl 単独のみ抑止する
    let suppress = modifiers.meta || modifiers.ctrl;
    let text = if suppress {
        String::new()
    } else {
        char_for_keysym(raw.keysym)
            .map(String::from)
            .unwrap_or_default()
    };
    Some(KeyEvent {
        keysym: raw.keysym,
        keycode: raw.keycode,
        text,
        modifiers,
        kind: KeyKind::Down,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(sym: u32, st: u32, release: bool) -> RawKey {
        RawKey {
            keysym: sym,
            keycode: 38,
            state: st,
            release,
        }
    }

    #[test]
    fn plain_letter_has_text() {
        let e = normalize(&raw(0x61, 0, false)).unwrap();
        assert_eq!(
            (e.keysym, e.text.as_str(), e.kind),
            (0x61, "a", KeyKind::Down)
        );
    }

    #[test]
    fn shifted_letter_keeps_xkb_case() {
        let e = normalize(&raw(0x41, state::SHIFT, false)).unwrap();
        assert_eq!(e.text, "A");
        assert!(e.modifiers.shift);
    }

    #[test]
    fn ctrl_and_super_suppress_text() {
        assert_eq!(normalize(&raw(0x61, state::CTRL, false)).unwrap().text, "");
        let e = normalize(&raw(0x61, state::SUPER, false)).unwrap();
        assert!(e.modifiers.meta);
        assert_eq!(e.text, "");
    }

    #[test]
    fn alt_keeps_text() {
        assert_eq!(normalize(&raw(0x61, state::ALT, false)).unwrap().text, "a");
    }

    #[test]
    fn non_modifier_release_is_ignored() {
        assert!(normalize(&raw(0x61, 0, true)).is_none());
        assert!(normalize(&raw(0xff0d, 0, true)).is_none());
    }

    #[test]
    fn modifier_press_and_release_are_flags_changed_with_after_state() {
        let p = normalize(&raw(keysym::SHIFT_L, 0, false)).unwrap();
        assert_eq!(p.kind, KeyKind::FlagsChanged);
        assert!(p.modifiers.shift);
        // 離上時、フロントの state には押下中の修飾が残っている
        let r = normalize(&raw(keysym::SHIFT_L, state::SHIFT, true)).unwrap();
        assert_eq!(r.kind, KeyKind::FlagsChanged);
        assert!(!r.modifiers.shift);
        let r = normalize(&raw(keysym::SUPER_R, state::SUPER | state::SHIFT, true)).unwrap();
        assert!(!r.modifiers.meta && r.modifiers.shift);
    }

    #[test]
    fn special_keys_pass_through_without_text() {
        let e = normalize(&raw(0xff0d, 0, false)).unwrap(); // Return
        assert_eq!((e.keysym, e.text.as_str()), (0xff0d, ""));
        let e = normalize(&raw(0xff23, 0, false)).unwrap(); // Henkan
        assert_eq!(e.keysym, 0xff23);
        assert_eq!(e.text, "");
    }

    #[test]
    fn unicode_and_keypad_keysyms_map_to_text() {
        assert_eq!(char_for_keysym(0x0100_3042), Some('あ'));
        assert_eq!(char_for_keysym(0xe9), Some('é'));
        assert_eq!(char_for_keysym(0xffb5), Some('5'));
        assert_eq!(char_for_keysym(0xffae), Some('.'));
        assert_eq!(char_for_keysym(0x7f), None);
        assert_eq!(char_for_keysym(0xff08), None);
        assert_eq!(char_for_keysym(0x0100_0007), None);
    }

    #[test]
    fn caps_lock_state_is_passed_through() {
        let e = normalize(&raw(0x41, state::CAPS_LOCK, false)).unwrap();
        assert!(e.modifiers.caps_lock);
    }
}
