//! Lone-Win and Ctrl+Esc state machine: decides pass/swallow/mask for each low-level keyboard event.

pub const VK_LWIN: u16 = 0x5B;
pub const VK_RWIN: u16 = 0x5C;
pub const MASK_VK: u16 = 0xE8;
const VK_S: u16 = 0x53;
const VK_Q: u16 = 0x51;
const VK_ESC: u16 = 0x1B;
/// Left, Right, D, F4: with Win+Ctrl they switch, add or close a virtual desktop.
const DESKTOP_KEYS: [u16; 4] = [0x25, 0x27, 0x44, 0x73];
/// The bits of `mod_bit` for Ctrl, left Ctrl and right Ctrl.
const CTRL: u16 = 1 << 1 | 1 << 5 | 1 << 6;

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Swallow,
    /// The hook injects `MASK_VK` down+up, then lets this event through.
    MaskThenPass,
}

#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    Toggle,
    OpenSearch,
    /// The virtual desktop changes: an open menu must go.
    Close,
}

#[derive(Debug, PartialEq)]
pub struct Decision {
    pub verdict: Verdict,
    pub action: Action,
}

pub struct WinKey {
    stage2: bool,
    /// Bit 0 = LWin held, bit 1 = RWin held.
    wins: u8,
    /// Another key was pressed while Win was held.
    combo: bool,
    /// We swallowed a Win+S/Q, so Windows never saw the combo and must be masked on Win-up.
    masked: bool,
    /// Held Shift/Ctrl/Alt variants, one bit each (see `mod_bit`).
    mods: u16,
    /// The vk whose down we swallowed; its up is swallowed too.
    swallowed: Option<u16>,
}

/// Shift/Ctrl/Alt generic (0x10-0x12) and left/right (0xA0-0xA5) VKs map to one bit each.
fn mod_bit(vk: u16) -> u16 {
    match vk {
        0x10..=0x12 => 1 << (vk - 0x10),
        0xA0..=0xA5 => 1 << (vk - 0xA0 + 3),
        _ => 0,
    }
}

fn d(verdict: Verdict, action: Action) -> Decision {
    Decision { verdict, action }
}

impl WinKey {
    pub fn new(stage2: bool) -> Self {
        Self {
            stage2,
            wins: 0,
            mods: 0,
            combo: false,
            masked: false,
            swallowed: None,
        }
    }

    /// Returns the machine to idle; Phase 2 calls it on session lock/unlock and desktop switch.
    pub fn reset(&mut self) {
        self.wins = 0;
        self.mods = 0;
        self.combo = false;
        self.masked = false;
        self.swallowed = None;
    }

    /// Ctrl is held, Shift and Alt are not.
    fn only_ctrl(&self) -> bool {
        self.mods & CTRL != 0 && self.mods & !CTRL == 0
    }

    pub fn on_key(&mut self, vk: u16, down: bool, injected: bool) -> Decision {
        if injected {
            return d(Verdict::Pass, Action::None);
        }
        if vk == VK_LWIN || vk == VK_RWIN {
            let bit = if vk == VK_LWIN { 1 } else { 2 };
            if down {
                // Our own bit still set after another key: Windows hid the key-up (an administrator window
                // was in front), as Win never auto-repeats after another key. This is a new press.
                if self.wins & !bit == 0 {
                    self.combo = false;
                    self.masked = false;
                }
                self.wins |= bit;
                return d(Verdict::Pass, Action::None);
            }
            if self.wins & bit == 0 {
                return d(Verdict::Pass, Action::None);
            }
            self.wins &= !bit;
            if self.wins != 0 {
                return d(Verdict::Pass, Action::None);
            }
            return match (self.combo, self.masked) {
                (false, _) => d(Verdict::MaskThenPass, Action::Toggle),
                (true, true) => d(Verdict::MaskThenPass, Action::None),
                (true, false) => d(Verdict::Pass, Action::None),
            };
        }
        let mb = mod_bit(vk);
        if mb != 0 {
            if down {
                self.mods |= mb
            } else {
                self.mods &= !mb
            }
        }
        if !down {
            if self.swallowed == Some(vk) {
                self.swallowed = None;
                return d(Verdict::Swallow, Action::None);
            }
            return d(Verdict::Pass, Action::None);
        }
        // Ctrl+Esc is the other key for Start. Its repeats are swallowed even after Ctrl is up.
        if vk == VK_ESC && (self.swallowed == Some(vk) || self.wins == 0 && self.only_ctrl()) {
            let repeat = self.swallowed.replace(vk) == Some(vk);
            return d(Verdict::Swallow, if repeat { Action::None } else { Action::Toggle });
        }
        if self.wins == 0 {
            return d(Verdict::Pass, Action::None);
        }
        self.combo = true;
        if self.only_ctrl() && DESKTOP_KEYS.contains(&vk) {
            return d(Verdict::Pass, Action::Close);
        }
        if self.stage2 && self.mods == 0 && (vk == VK_S || vk == VK_Q) {
            self.masked = true;
            let repeat = self.swallowed == Some(vk);
            self.swallowed = Some(vk);
            return d(
                Verdict::Swallow,
                if repeat {
                    Action::None
                } else {
                    Action::OpenSearch
                },
            );
        }
        d(Verdict::Pass, Action::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass() -> Decision {
        d(Verdict::Pass, Action::None)
    }
    fn toggle() -> Decision {
        d(Verdict::MaskThenPass, Action::Toggle)
    }

    #[test]
    fn lone_press_toggles() {
        let mut w = WinKey::new(false);
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), toggle());
    }

    #[test]
    fn rwin_same_as_lwin() {
        let mut w = WinKey::new(false);
        assert_eq!(w.on_key(VK_RWIN, true, false), pass());
        assert_eq!(w.on_key(VK_RWIN, false, false), toggle());
    }

    #[test]
    fn combo_passes_without_toggle() {
        let mut w = WinKey::new(false);
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(w.on_key(0x52, true, false), pass());
        assert_eq!(w.on_key(0x52, false, false), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), pass());
    }

    #[test]
    fn autorepeat_is_still_lone() {
        let mut w = WinKey::new(false);
        for _ in 0..5 {
            assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        }
        assert_eq!(w.on_key(VK_LWIN, false, false), toggle());
    }

    #[test]
    fn injected_ignored() {
        let mut w = WinKey::new(false);
        assert_eq!(w.on_key(VK_LWIN, true, true), pass());
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), toggle());
    }

    #[test]
    fn own_mask_key_ignored() {
        let mut w = WinKey::new(false);
        w.on_key(VK_LWIN, true, false);
        assert_eq!(w.on_key(MASK_VK, true, true), pass());
        assert_eq!(w.on_key(MASK_VK, false, true), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), toggle());
    }

    #[test]
    fn unmatched_win_up_passes() {
        let mut w = WinKey::new(false);
        assert_eq!(w.on_key(VK_LWIN, false, false), pass());
    }

    #[test]
    fn reset_clears_stuck_state() {
        let mut w = WinKey::new(false);
        w.on_key(VK_LWIN, true, false);
        w.on_key(0x52, true, false); // combo flag set, then the Win-up is lost
        w.reset();
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), toggle());
    }

    #[test]
    fn win_up_hidden_after_a_combo_does_not_spoil_the_next_press() {
        let mut w = WinKey::new(false);
        w.on_key(VK_LWIN, true, false);
        w.on_key(0x31, true, false); // Win+1 brought an administrator window to the front: both key-ups are lost
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), toggle());
    }

    fn modified_search_passes(m: u16, k: u16) {
        let mut w = WinKey::new(true);
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(w.on_key(m, true, false), pass());
        assert_eq!(w.on_key(k, true, false), pass());
        assert_eq!(w.on_key(k, false, false), pass());
        assert_eq!(w.on_key(m, false, false), pass());
        assert_eq!(w.on_key(VK_LWIN, false, false), pass());
    }

    #[test]
    fn stage2_win_shift_s_passes() {
        modified_search_passes(0xA0, 0x53);
    }

    #[test]
    fn stage2_win_ctrl_q_passes() {
        modified_search_passes(0xA2, 0x51);
    }

    #[test]
    fn stage1_win_s_passes() {
        let mut w = WinKey::new(false);
        w.on_key(VK_LWIN, true, false);
        assert_eq!(w.on_key(0x53, true, false), pass());
    }

    fn search(vk: u16) {
        let mut w = WinKey::new(true);
        assert_eq!(w.on_key(VK_LWIN, true, false), pass());
        assert_eq!(
            w.on_key(vk, true, false),
            d(Verdict::Swallow, Action::OpenSearch)
        );
        assert_eq!(
            w.on_key(vk, false, false),
            d(Verdict::Swallow, Action::None)
        );
        assert_eq!(
            w.on_key(VK_LWIN, false, false),
            d(Verdict::MaskThenPass, Action::None)
        );
    }

    #[test]
    fn stage2_win_s_opens_search() {
        search(0x53);
    }

    #[test]
    fn stage2_win_q_opens_search() {
        search(0x51);
    }

    #[test]
    fn ctrl_esc_toggles_once_and_is_swallowed() {
        let swallow = || d(Verdict::Swallow, Action::None);
        let mut w = WinKey::new(false);
        w.on_key(0xA2, true, false);
        assert_eq!(w.on_key(VK_ESC, true, false), d(Verdict::Swallow, Action::Toggle));
        assert_eq!(w.on_key(VK_ESC, true, false), swallow());
        assert_eq!(w.on_key(0xA2, false, false), pass());
        assert_eq!(w.on_key(VK_ESC, true, false), swallow());
        assert_eq!(w.on_key(VK_ESC, false, false), swallow());
        assert_eq!(w.on_key(VK_ESC, true, false), pass()); // a plain Esc
        assert_eq!(w.on_key(VK_ESC, false, false), pass());
        // Ctrl+Shift+Esc is Task Manager; Alt and Win make other shortcuts.
        for other in [0xA0, 0xA4, VK_LWIN] {
            let mut w = WinKey::new(false);
            w.on_key(0xA2, true, false);
            w.on_key(other, true, false);
            assert_eq!(w.on_key(VK_ESC, true, false), pass());
        }
    }

    #[test]
    fn switching_the_virtual_desktop_closes() {
        for (ctrl, key, action) in [(true, 0x25, Action::Close), (true, 0x44, Action::Close), (false, 0x25, Action::None), (false, 0x56, Action::None), (true, 0x20, Action::None)] {
            let mut w = WinKey::new(false);
            w.on_key(VK_LWIN, true, false);
            if ctrl {
                w.on_key(0xA2, true, false);
            }
            assert_eq!(w.on_key(key, true, false), d(Verdict::Pass, action));
        }
    }

    #[test]
    fn key_without_win_passes() {
        let mut w = WinKey::new(true);
        assert_eq!(w.on_key(0x41, true, false), pass());
        assert_eq!(w.on_key(0x41, false, false), pass());
    }
}
