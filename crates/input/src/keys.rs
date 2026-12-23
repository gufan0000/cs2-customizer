use windows::Win32::UI::Input::{KeyboardAndMouse::GetAsyncKeyState, RAWKEYBOARD};

pub const MOUSE: [u16; 5] = [1, 2, 4, 5, 6];
// 两个回车共用 VK_RETURN，只有原始事件能区分。
pub const NUM_ENTER: u16 = 0x10d;
const NAMED: &[(&str, u16)] = &[
    ("backspace", 8),
    ("tab", 9),
    ("enter", 13),
    ("pause", 19),
    ("capslock", 20),
    ("escape", 27),
    ("space", 32),
    ("pageup", 33),
    ("pagedown", 34),
    ("end", 35),
    ("home", 36),
    ("left", 37),
    ("up", 38),
    ("right", 39),
    ("down", 40),
    ("printscreen", 44),
    ("insert", 45),
    ("delete", 46),
    ("contextmenu", 93),
    ("num*", 106),
    ("num+", 107),
    ("num,", 108),
    ("num-", 109),
    ("num.", 110),
    ("num/", 111),
    ("numenter", NUM_ENTER),
    ("numlock", 144),
    ("scrolllock", 145),
    ("shiftleft", 160),
    ("shiftright", 161),
    ("controlleft", 162),
    ("controlright", 163),
    ("altleft", 164),
    ("altright", 165),
    ("browserback", 166),
    ("browserforward", 167),
    ("browserrefresh", 168),
    ("browserstop", 169),
    ("browsersearch", 170),
    ("browserfavorites", 171),
    ("browserhome", 172),
    ("audiovolumemute", 173),
    ("audiovolumedown", 174),
    ("audiovolumeup", 175),
    ("mediatracknext", 176),
    ("mediatrackprevious", 177),
    ("mediastop", 178),
    ("mediaplaypause", 179),
    ("launchmail", 180),
    ("mediaselect", 181),
    ("launchapp1", 182),
    ("launchapp2", 183),
    (";", 186),
    ("=", 187),
    (",", 188),
    ("-", 189),
    (".", 190),
    ("/", 191),
    ("`", 192),
    ("[", 219),
    ("\\", 220),
    ("]", 221),
    ("'", 222),
    ("intlbackslash", 226),
];

fn code(s: &str) -> Option<u16> {
    match s.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase() as u16),
        [b'n', b'u', b'm', d @ b'0'..=b'9'] => Some(96 + (d - b'0') as u16),
        [b'm', b'o', b'u', b's', b'e', d @ b'1'..=b'5'] => Some(MOUSE[(d - b'1') as usize]),
        [b'f', b'1'..=b'9', ..] => s[1..]
            .parse::<u16>()
            .ok()
            .filter(|n| *n <= 24)
            .map(|n| 111 + n),
        _ => NAMED.iter().find(|k| k.0 == s).map(|k| k.1),
    }
}

pub const MODS: [u16; 4] = [162, 164, 160, 91];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    pub vk: u16,
    pub mods: u8,
}
impl Key {
    pub fn parse(mut s: &str) -> Option<Self> {
        let mut mods = 0;
        while let Some((prefix, rest)) = s.split_once('+') {
            let Some(i) = ["ctrl", "alt", "shift", "win"]
                .iter()
                .position(|p| *p == prefix)
            else {
                break;
            };
            if mods & (1 << i) != 0 {
                return None;
            }
            mods |= 1 << i;
            s = rest;
        }
        let vk = code(s)?;
        Some(Self { vk, mods })
    }
    pub fn held(self) -> bool {
        let pressed = |k: u16| unsafe { GetAsyncKeyState(k as i32) < 0 };
        let other = match self.vk {
            96..=105 => [45, 35, 40, 34, 37, 12, 39, 36, 38, 33][(self.vk - 96) as usize],
            110 => 46,
            NUM_ENTER => 13,
            _ => self.vk,
        };
        (pressed(self.vk & 255) || (other != self.vk && pressed(other)))
            && MODS
                .iter()
                .enumerate()
                .all(|(i, k)| self.mods & (1 << i) == 0 || pressed(*k) || pressed(k + 1))
    }
}

pub fn keyboard(k: RAWKEYBOARD) -> u16 {
    let ext = k.Flags & 2 != 0;
    match k.VKey {
        16 => 160 + u16::from(k.MakeCode == 0x36),
        17 => 162 + u16::from(ext),
        18 => 164 + u16::from(ext),
        13 if ext => NUM_ENTER,
        // NumLock 关掉时，数字键和导航键共用虚拟键码。
        12 | 33..=40 | 45 | 46 if !ext && (0x47..=0x53).contains(&k.MakeCode) => {
            [103, 104, 105, 109, 100, 101, 102, 107, 97, 98, 99, 96, 110]
                [(k.MakeCode - 0x47) as usize]
        }
        _ => k.VKey,
    }
}
