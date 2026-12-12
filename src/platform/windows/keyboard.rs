// Modified for gpui-hrn (see NOTICE).
use anyhow::Result;
use collections::HashMap;
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        GetKeyboardLayout, GetKeyboardLayoutNameW, HKL, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC,
        MapVirtualKeyExW, MapVirtualKeyW, ToUnicode, ToUnicodeEx, VIRTUAL_KEY, VK_0, VK_1, VK_2,
        VK_3, VK_4, VK_5, VK_6, VK_7, VK_8, VK_9, VK_A, VK_ABNT_C1, VK_CONTROL, VK_MENU, VK_OEM_1,
        VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_8, VK_OEM_102,
        VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_SHIFT, VK_Z,
    },
    WindowsAndMessaging::KL_NAMELENGTH,
};
use windows_core::HSTRING;

use crate::{
    KeybindingKeystroke, Keystroke, Modifiers, PlatformKeyboardLayout, PlatformKeyboardMapper,
};

pub(crate) struct WindowsKeyboardLayout {
    id: String,
    name: String,
}

pub(crate) struct WindowsKeyboardMapper {
    key_to_vkey: HashMap<String, (u16, bool)>,
    vkey_to_key: HashMap<u16, String>,
    vkey_to_shifted: HashMap<u16, String>,
}

impl PlatformKeyboardLayout for WindowsKeyboardLayout {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl PlatformKeyboardMapper for WindowsKeyboardMapper {
    fn map_key_equivalent(
        &self,
        mut keystroke: Keystroke,
        use_key_equivalents: bool,
    ) -> KeybindingKeystroke {
        let Some((vkey, shifted_key)) = self.get_vkey_from_key(&keystroke.key, use_key_equivalents)
        else {
            return KeybindingKeystroke::from_keystroke(keystroke);
        };
        if shifted_key && keystroke.modifiers.shift {
            log::warn!(
                "Keystroke '{}' has both shift and a shifted key, this is likely a bug",
                keystroke.key
            );
        }

        let shift = shifted_key || keystroke.modifiers.shift;
        keystroke.modifiers.shift = false;

        let Some(key) = self.vkey_to_key.get(&vkey).cloned() else {
            log::error!(
                "Failed to map key equivalent '{:?}' to a valid key",
                keystroke
            );
            return KeybindingKeystroke::from_keystroke(keystroke);
        };

        keystroke.key = if shift {
            let Some(shifted_key) = self.vkey_to_shifted.get(&vkey).cloned() else {
                log::error!(
                    "Failed to map keystroke {:?} with virtual key '{:?}' to a shifted key",
                    keystroke,
                    vkey
                );
                return KeybindingKeystroke::from_keystroke(keystroke);
            };
            shifted_key
        } else {
            key.clone()
        };

        let modifiers = Modifiers {
            shift,
            ..keystroke.modifiers
        };

        KeybindingKeystroke::new(keystroke, modifiers, key)
    }

    fn get_key_equivalents(&self) -> Option<&HashMap<char, char>> {
        None
    }
}

impl WindowsKeyboardLayout {
    pub(crate) fn new() -> Result<Self> {
        let mut buffer = [0u16; KL_NAMELENGTH as usize];
        unsafe { GetKeyboardLayoutNameW(&mut buffer)? };
        let id = HSTRING::from_wide(&buffer).to_string();
        let entry = windows_registry::LOCAL_MACHINE.open(format!(
            "System\\CurrentControlSet\\Control\\Keyboard Layouts\\{}",
            id
        ))?;
        let name = entry.get_hstring("Layout Text")?.to_string();
        Ok(Self { id, name })
    }

    pub(crate) fn unknown() -> Self {
        Self {
            id: "unknown".to_string(),
            name: "unknown".to_string(),
        }
    }

    pub(crate) fn uses_altgr(&self) -> bool {
        // Check if this is a known AltGr layout by examining the layout ID
        // The layout ID is a hex string like "00000409" (US) or "00000407" (German)
        // Extract the language ID (last 4 bytes)
        let id_bytes = self.id.as_bytes();
        if id_bytes.len() >= 4 {
            let lang_id = &id_bytes[id_bytes.len() - 4..];
            // List of keyboard layouts that use AltGr (non-exhaustive)
            matches!(
                lang_id,
                b"0407" | // German
                b"040C" | // French
                b"040A" | // Spanish
                b"0415" | // Polish
                b"0413" | // Dutch
                b"0816" | // Portuguese
                b"041D" | // Swedish
                b"0414" | // Norwegian
                b"040B" | // Finnish
                b"041F" | // Turkish
                b"0419" | // Russian
                b"0405" | // Czech
                b"040E" | // Hungarian
                b"0424" | // Slovenian
                b"041B" | // Slovak
                b"0418" // Romanian
            )
        } else {
            false
        }
    }
}

impl WindowsKeyboardMapper {
    pub(crate) fn new() -> Self {
        let mut key_to_vkey = HashMap::default();
        let mut vkey_to_key = HashMap::default();
        let mut vkey_to_shifted = HashMap::default();
        for vkey in CANDIDATE_VKEYS {
            if let Some(key) = get_key_from_vkey(*vkey) {
                key_to_vkey.insert(key.clone(), (vkey.0, false));
                vkey_to_key.insert(vkey.0, key);
            }
            let scan_code = unsafe { MapVirtualKeyW(vkey.0 as u32, MAPVK_VK_TO_VSC) };
            if scan_code == 0 {
                continue;
            }
            if let Some(shifted_key) = get_shifted_key(*vkey, scan_code) {
                key_to_vkey.insert(shifted_key.clone(), (vkey.0, true));
                vkey_to_shifted.insert(vkey.0, shifted_key);
            }
        }
        Self {
            key_to_vkey,
            vkey_to_key,
            vkey_to_shifted,
        }
    }

    fn get_vkey_from_key(&self, key: &str, use_key_equivalents: bool) -> Option<(u16, bool)> {
        if use_key_equivalents {
            get_vkey_from_key_with_us_layout(key)
        } else {
            self.key_to_vkey.get(key).cloned()
        }
    }
}

pub(crate) fn get_keystroke_key(
    vkey: VIRTUAL_KEY,
    scan_code: u32,
    modifiers: &mut Modifiers,
) -> Option<String> {
    resolve_keystroke_key(vkey, scan_code, modifiers, unsafe { GetKeyboardLayout(0) })
}

fn resolve_keystroke_key(
    vkey: VIRTUAL_KEY,
    scan_code: u32,
    modifiers: &mut Modifiers,
    layout: HKL,
) -> Option<String> {
    let key = layout_key(vkey, layout);
    // Non-Latin layouts report their own characters for these keys (Russian: ё for `, б for ,),
    // so ctrl-` would never match a binding. Chords take the US key at the same position.
    if modifiers.control || modifiers.alt || modifiers.platform {
        if let Some(us_key) = chord_key(vkey, key.as_deref()) {
            return Some(us_key.to_string());
        }
    }
    if modifiers.shift && need_to_convert_to_shifted_key(vkey) {
        shifted_layout_key(vkey, scan_code, layout).inspect(|_| {
            modifiers.shift = false;
        })
    } else {
        key
    }
}

/// The US key to use for a chord when the layout gives `vkey` a key outside ASCII.
fn chord_key(vkey: VIRTUAL_KEY, layout_key: Option<&str>) -> Option<&'static str> {
    if layout_key.is_some_and(|key| key.is_ascii()) {
        return None;
    }
    us_key_for_vkey(vkey)
}

fn us_key_for_vkey(vkey: VIRTUAL_KEY) -> Option<&'static str> {
    const LETTERS: [&str; 26] = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r",
        "s", "t", "u", "v", "w", "x", "y", "z",
    ];
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    Some(match vkey {
        _ if (VK_A.0..=VK_Z.0).contains(&vkey.0) => LETTERS[(vkey.0 - VK_A.0) as usize],
        _ if (VK_0.0..=VK_9.0).contains(&vkey.0) => DIGITS[(vkey.0 - VK_0.0) as usize],
        VK_OEM_3 => "`",
        VK_OEM_MINUS => "-",
        VK_OEM_PLUS => "=",
        VK_OEM_4 => "[",
        VK_OEM_6 => "]",
        VK_OEM_5 => "\\",
        VK_OEM_1 => ";",
        VK_OEM_7 => "'",
        VK_OEM_COMMA => ",",
        VK_OEM_PERIOD => ".",
        VK_OEM_2 => "/",
        _ => return None,
    })
}

fn get_key_from_vkey(vkey: VIRTUAL_KEY) -> Option<String> {
    layout_key(vkey, unsafe { GetKeyboardLayout(0) })
}

fn layout_key(vkey: VIRTUAL_KEY, layout: HKL) -> Option<String> {
    let key_data = unsafe { MapVirtualKeyExW(vkey.0 as u32, MAPVK_VK_TO_CHAR, Some(layout)) };
    if key_data == 0 {
        return None;
    }

    // The high word contains dead key flag, the low word contains the character
    let key = char::from_u32(key_data & 0xFFFF)?;

    Some(key.to_ascii_lowercase().to_string())
}

#[inline]
fn need_to_convert_to_shifted_key(vkey: VIRTUAL_KEY) -> bool {
    matches!(
        vkey,
        VK_OEM_3
            | VK_OEM_MINUS
            | VK_OEM_PLUS
            | VK_OEM_4
            | VK_OEM_5
            | VK_OEM_6
            | VK_OEM_1
            | VK_OEM_7
            | VK_OEM_COMMA
            | VK_OEM_PERIOD
            | VK_OEM_2
            | VK_OEM_102
            | VK_OEM_8
            | VK_ABNT_C1
            | VK_0
            | VK_1
            | VK_2
            | VK_3
            | VK_4
            | VK_5
            | VK_6
            | VK_7
            | VK_8
            | VK_9
    )
}

fn get_shifted_key(vkey: VIRTUAL_KEY, scan_code: u32) -> Option<String> {
    generate_key_char(vkey, scan_code, false, true, false)
}

fn shifted_layout_key(vkey: VIRTUAL_KEY, scan_code: u32, layout: HKL) -> Option<String> {
    let mut state = [0; 256];
    state[VK_SHIFT.0 as usize] = 0x80;
    let mut buffer = [0; 8];
    let len = unsafe {
        ToUnicodeEx(
            vkey.0 as u32,
            scan_code,
            &state,
            &mut buffer,
            1 << 2,
            Some(layout),
        )
    };
    key_from_utf16(&buffer, len)
}

pub(crate) fn generate_key_char(
    vkey: VIRTUAL_KEY,
    scan_code: u32,
    control: bool,
    shift: bool,
    alt: bool,
) -> Option<String> {
    let mut state = [0; 256];
    if control {
        state[VK_CONTROL.0 as usize] = 0x80;
    }
    if shift {
        state[VK_SHIFT.0 as usize] = 0x80;
    }
    if alt {
        state[VK_MENU.0 as usize] = 0x80;
    }

    let mut buffer = [0; 8];
    let len = unsafe { ToUnicode(vkey.0 as u32, scan_code, Some(&state), &mut buffer, 1 << 2) };

    key_from_utf16(&buffer, len)
}

fn key_from_utf16(buffer: &[u16], len: i32) -> Option<String> {
    match len {
        len if len > 0 => String::from_utf16(&buffer[..len as usize])
            .ok()
            .filter(|candidate| {
                !candidate.is_empty() && !candidate.chars().next().unwrap().is_control()
            }),
        len if len < 0 => String::from_utf16(&buffer[..(-len as usize)]).ok(),
        _ => None,
    }
}

fn get_vkey_from_key_with_us_layout(key: &str) -> Option<(u16, bool)> {
    match key {
        // ` => VK_OEM_3
        "`" => Some((VK_OEM_3.0, false)),
        "~" => Some((VK_OEM_3.0, true)),
        "1" => Some((VK_1.0, false)),
        "!" => Some((VK_1.0, true)),
        "2" => Some((VK_2.0, false)),
        "@" => Some((VK_2.0, true)),
        "3" => Some((VK_3.0, false)),
        "#" => Some((VK_3.0, true)),
        "4" => Some((VK_4.0, false)),
        "$" => Some((VK_4.0, true)),
        "5" => Some((VK_5.0, false)),
        "%" => Some((VK_5.0, true)),
        "6" => Some((VK_6.0, false)),
        "^" => Some((VK_6.0, true)),
        "7" => Some((VK_7.0, false)),
        "&" => Some((VK_7.0, true)),
        "8" => Some((VK_8.0, false)),
        "*" => Some((VK_8.0, true)),
        "9" => Some((VK_9.0, false)),
        "(" => Some((VK_9.0, true)),
        "0" => Some((VK_0.0, false)),
        ")" => Some((VK_0.0, true)),
        "-" => Some((VK_OEM_MINUS.0, false)),
        "_" => Some((VK_OEM_MINUS.0, true)),
        "=" => Some((VK_OEM_PLUS.0, false)),
        "+" => Some((VK_OEM_PLUS.0, true)),
        "[" => Some((VK_OEM_4.0, false)),
        "{" => Some((VK_OEM_4.0, true)),
        "]" => Some((VK_OEM_6.0, false)),
        "}" => Some((VK_OEM_6.0, true)),
        "\\" => Some((VK_OEM_5.0, false)),
        "|" => Some((VK_OEM_5.0, true)),
        ";" => Some((VK_OEM_1.0, false)),
        ":" => Some((VK_OEM_1.0, true)),
        "'" => Some((VK_OEM_7.0, false)),
        "\"" => Some((VK_OEM_7.0, true)),
        "," => Some((VK_OEM_COMMA.0, false)),
        "<" => Some((VK_OEM_COMMA.0, true)),
        "." => Some((VK_OEM_PERIOD.0, false)),
        ">" => Some((VK_OEM_PERIOD.0, true)),
        "/" => Some((VK_OEM_2.0, false)),
        "?" => Some((VK_OEM_2.0, true)),
        _ => None,
    }
}

const CANDIDATE_VKEYS: &[VIRTUAL_KEY] = &[
    VK_OEM_3,
    VK_OEM_MINUS,
    VK_OEM_PLUS,
    VK_OEM_4,
    VK_OEM_5,
    VK_OEM_6,
    VK_OEM_1,
    VK_OEM_7,
    VK_OEM_COMMA,
    VK_OEM_PERIOD,
    VK_OEM_2,
    VK_OEM_102,
    VK_OEM_8,
    VK_ABNT_C1,
    VK_0,
    VK_1,
    VK_2,
    VK_3,
    VK_4,
    VK_5,
    VK_6,
    VK_7,
    VK_8,
    VK_9,
];

#[cfg(test)]
mod tests {
    use crate::{Keystroke, Modifiers, PlatformKeyboardMapper, WindowsKeyboardMapper};

    #[test]
    fn test_keyboard_mapper() {
        let mapper = WindowsKeyboardMapper::new();

        // Normal case
        let keystroke = Keystroke {
            modifiers: Modifiers::control(),
            key: "a".to_string(),
            key_char: None,
        };
        let mapped = mapper.map_key_equivalent(keystroke.clone(), true);
        assert_eq!(*mapped.inner(), keystroke);
        assert_eq!(mapped.key(), "a");
        assert_eq!(*mapped.modifiers(), Modifiers::control());

        // Shifted case, ctrl-$
        let keystroke = Keystroke {
            modifiers: Modifiers::control(),
            key: "$".to_string(),
            key_char: None,
        };
        let mapped = mapper.map_key_equivalent(keystroke.clone(), true);
        assert_eq!(*mapped.inner(), keystroke);
        assert_eq!(mapped.key(), "4");
        assert_eq!(*mapped.modifiers(), Modifiers::control_shift());

        // Shifted case, but shift is true
        let keystroke = Keystroke {
            modifiers: Modifiers::control_shift(),
            key: "$".to_string(),
            key_char: None,
        };
        let mapped = mapper.map_key_equivalent(keystroke, true);
        assert_eq!(mapped.inner().modifiers, Modifiers::control());
        assert_eq!(mapped.key(), "4");
        assert_eq!(*mapped.modifiers(), Modifiers::control_shift());

        // Windows style
        let keystroke = Keystroke {
            modifiers: Modifiers::control_shift(),
            key: "4".to_string(),
            key_char: None,
        };
        let mapped = mapper.map_key_equivalent(keystroke, true);
        assert_eq!(mapped.inner().modifiers, Modifiers::control());
        assert_eq!(mapped.inner().key, "$");
        assert_eq!(mapped.key(), "4");
        assert_eq!(*mapped.modifiers(), Modifiers::control_shift());
    }

    use super::{chord_key, layout_key, resolve_keystroke_key};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayoutList, HKL, MAPVK_VK_TO_VSC, MapVirtualKeyW, VIRTUAL_KEY, VK_A, VK_C,
        VK_OEM_3, VK_OEM_COMMA, VK_V, VK_Z,
    };

    #[test]
    fn chords_on_non_latin_keys_use_the_us_key() {
        assert_eq!(chord_key(VK_C, Some("\u{421}")), Some("c"));
        assert_eq!(chord_key(VK_Z, Some("\u{42f}")), Some("z"));
        assert_eq!(chord_key(VK_OEM_3, Some("\u{451}")), Some("`"));
        assert_eq!(chord_key(VK_OEM_COMMA, Some("\u{411}")), Some(","));
        // Dead keys and keys the layout leaves empty still get a usable chord key.
        assert_eq!(chord_key(VK_A, None), Some("a"));
        // Latin layouts keep their own key, so AZERTY's A stays "a" and QWERTZ's Z stays "z".
        assert_eq!(chord_key(VK_C, Some("c")), None);
        assert_eq!(chord_key(VK_OEM_3, Some("`")), None);
        assert_eq!(chord_key(VIRTUAL_KEY(0xFF), Some("\u{421}")), None);
    }

    fn installed_layout(lang: u16) -> Option<HKL> {
        let mut layouts = [HKL::default(); 32];
        let n = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) }.max(0) as usize;
        layouts[..n]
            .iter()
            .copied()
            .find(|hkl| (hkl.0 as usize & 0xFFFF) as u16 == lang)
    }

    #[test]
    fn russian_layout_resolves_chords_by_position() {
        let (Some(us), Some(ru)) = (installed_layout(0x0409), installed_layout(0x0419)) else {
            eprintln!("skipped: needs both the US and the Russian layout installed");
            return;
        };
        let resolve = |vkey: VIRTUAL_KEY, mut modifiers: Modifiers, layout: HKL| {
            let scan_code = unsafe { MapVirtualKeyW(vkey.0 as u32, MAPVK_VK_TO_VSC) };
            let key = resolve_keystroke_key(vkey, scan_code, &mut modifiers, layout);
            (key.unwrap_or_default(), modifiers)
        };

        // Letters already map to Latin on Russian; the punctuation keys do not.
        assert_eq!(layout_key(VK_C, ru).as_deref(), Some("c"));
        assert_eq!(layout_key(VK_OEM_3, ru).as_deref(), Some("\u{451}"));
        assert_eq!(layout_key(VK_OEM_COMMA, ru).as_deref(), Some("\u{431}"));
        for (vkey, latin) in [(VK_A, "a"), (VK_C, "c"), (VK_V, "v"), (VK_Z, "z")] {
            for layout in [us, ru] {
                let (key, modifiers) = resolve(vkey, Modifiers::control(), layout);
                assert_eq!(key, latin);
                assert_eq!(modifiers, Modifiers::control());
                let (key, _) = resolve(vkey, Modifiers::control_shift(), layout);
                assert_eq!(key, latin);
                let (key, _) = resolve(vkey, Modifiers::alt(), layout);
                assert_eq!(key, latin);
            }
        }
        for (vkey, us_key) in [(VK_OEM_3, "`"), (VK_OEM_COMMA, ",")] {
            assert_eq!(resolve(vkey, Modifiers::control(), ru).0, us_key);
            assert_eq!(resolve(vkey, Modifiers::control(), us).0, us_key);
            let (key, modifiers) = resolve(vkey, Modifiers::control_shift(), ru);
            assert_eq!(
                (key.as_str(), modifiers),
                (us_key, Modifiers::control_shift())
            );
        }
        // Without a chord the Russian layout keeps its own keys.
        assert_eq!(resolve(VK_OEM_3, Modifiers::none(), ru).0, "\u{451}");
        assert_eq!(resolve(VK_OEM_COMMA, Modifiers::shift(), ru).0, "\u{411}");
    }
}
