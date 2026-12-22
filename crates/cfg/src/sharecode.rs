//! 18 字节大端整数，分享码从低位开始写。v1 的距离单位与新版不同。
use model::{Crosshair as Overlay, CrosshairShape as Shape};
const DIGITS: &[u8] = b"ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Checksum,
    Version,
    Legacy,
    Range,
    Custom,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Format => "分享码格式错误",
            Self::Checksum => "分享码校验失败",
            Self::Version => "未知版本",
            Self::Legacy => "旧版分享码仅可读取",
            Self::Range => "准心参数超出范围",
            Self::Custom => "无法导出自绘准心",
        })
    }
}
impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq)]
pub struct Legacy {
    pub outline: f32,
    pub fixed_crosshair_gap: f32,
    pub color: u8,
    pub deployed_weapon_gap_enabled: bool,
    pub alpha_enabled: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Crosshair {
    pub version: u8,
    pub style: u8,
    pub follow_recoil: bool,
    pub center_dot_enabled: bool,
    pub t_style_enabled: bool,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
    pub gap: f32,
    pub length: f32,
    pub thickness: f32,
    pub dynamic_spread_limit: u8,
    pub split_distance: u8,
    pub inner_split_alpha: f32,
    pub outer_split_alpha: f32,
    pub split_size_ratio: f32,
    pub screen_height: u16,
    /// v1、v3 的描边开关用 0/1 表示。
    pub outline_mode: u8,
    pub legacy: Option<Legacy>,
    // 保留未定义位，避免导入再导出清零。
    raw: [u8; 18],
}
fn checksum(b: &[u8; 18]) -> u8 {
    b[1..].iter().copied().fold(0, u8::wrapping_add)
}
pub fn decode(code: &str) -> Result<Crosshair, Error> {
    let body = code.trim().strip_prefix("CSGO").ok_or(Error::Format)?;
    if !body.is_ascii() || body.len() > 30 {
        return Err(Error::Format);
    }
    let mut digits = body.strip_prefix('-').unwrap_or(body).split('-');
    let mut bytes = Vec::new();
    for part in digits.by_ref() {
        if part.is_empty() || part.len() % 5 != 0 {
            return Err(Error::Format);
        }
        bytes.extend_from_slice(part.as_bytes());
    }
    if bytes.len() != 25 {
        return Err(Error::Format);
    }
    let mut b = [0u8; 18];
    for ch in bytes.into_iter().rev() {
        let mut carry = DIGITS.iter().position(|&x| x == ch).ok_or(Error::Format)? as u16;
        for x in b.iter_mut().rev() {
            carry += *x as u16 * DIGITS.len() as u16;
            *x = carry as u8;
            carry >>= 8;
        }
        if carry != 0 {
            return Err(Error::Format);
        }
    }
    if checksum(&b) != b[0] {
        return Err(Error::Checksum);
    }
    let version = b[1];
    if version == 1 {
        return Ok(Crosshair {
            version,
            style: b[13] >> 1 & 7,
            follow_recoil: b[8] & 128 != 0,
            center_dot_enabled: b[13] & 16 != 0,
            t_style_enabled: b[13] & 128 != 0,
            red: b[4],
            green: b[5],
            blue: b[6],
            alpha: b[7],
            gap: b[2] as i8 as f32 / 10.,
            length: b[14] as f32 / 10.,
            thickness: b[12] as f32 / 10.,
            dynamic_spread_limit: 0,
            split_distance: b[8] & 7,
            inner_split_alpha: (b[10] >> 4) as f32 / 10.,
            outer_split_alpha: (b[11] & 15) as f32 / 10.,
            split_size_ratio: (b[11] >> 4) as f32 / 10.,
            screen_height: 0,
            outline_mode: b[10] >> 3 & 1,
            legacy: Some(Legacy {
                outline: b[3] as f32 / 2.,
                fixed_crosshair_gap: b[9] as i8 as f32 / 10.,
                color: b[10] & 7,
                deployed_weapon_gap_enabled: b[13] & 32 != 0,
                alpha_enabled: b[13] & 64 != 0,
            }),
            raw: b,
        });
    }
    if !matches!(version, 3 | 4) {
        return Err(Error::Version);
    }
    let bits = u32::from_le_bytes([b[10], b[11], b[12], b[13]]);
    Ok(Crosshair {
        version,
        style: b[2] & 15,
        follow_recoil: b[2] & 16 != 0,
        center_dot_enabled: b[2] & 64 != 0,
        t_style_enabled: b[2] & 128 != 0,
        red: b[3],
        green: b[4],
        blue: b[5],
        alpha: b[6],
        gap: b[7].into(),
        length: b[8].into(),
        dynamic_spread_limit: b[9],
        split_distance: b[10] & 127,
        inner_split_alpha: ((bits >> 7) & 31) as f32 / 20.,
        outer_split_alpha: (((bits >> 12) & 15) + 6) as f32 / 20.,
        split_size_ratio: (b[12] & 127) as f32 / 100.,
        thickness: ((bits >> 23) & 31) as f32,
        screen_height: u16::from_le_bytes([b[14], b[15]]),
        outline_mode: if version == 3 {
            b[2] >> 5 & 1
        } else {
            b[13] >> 4 & 3
        },
        legacy: None,
        raw: b,
    })
}

fn render(mut b: [u8; 18]) -> String {
    let mut code = String::from("CSGO");
    for i in 0..25 {
        if i % 5 == 0 {
            code.push('-')
        }
        let mut rem = 0usize;
        for x in &mut b {
            let n = (rem << 8) + *x as usize;
            *x = (n / DIGITS.len()) as u8;
            rem = n % DIGITS.len();
        }
        code.push(DIGITS[rem] as char)
    }
    code
}
fn quantize(v: f32, max: u32) -> Result<u32, Error> {
    if !(0.0..=max as f32).contains(&v) {
        return Err(Error::Range);
    }
    Ok(v.round_ties_even() as u32)
}
pub fn encode(c: &Crosshair) -> Result<String, Error> {
    match c.version {
        1 => return Err(Error::Legacy),
        3 | 4 => {}
        _ => return Err(Error::Version),
    }
    if c.legacy.is_some()
        || c.style > 15
        || c.split_distance > 127
        || c.outline_mode > if c.version == 3 { 1 } else { 3 }
    {
        return Err(Error::Range);
    }
    let mut b = c.raw;
    b[1] = c.version;
    b[2] = c.style
        | ((c.follow_recoil as u8) << 4)
        | ((c.center_dot_enabled as u8) << 6)
        | ((c.t_style_enabled as u8) << 7)
        | if c.version == 3 {
            c.outline_mode << 5
        } else {
            b[2] & 32
        };
    b[3..10].copy_from_slice(&[
        c.red,
        c.green,
        c.blue,
        c.alpha,
        quantize(c.gap, 255)? as u8,
        quantize(c.length, 255)? as u8,
        c.dynamic_spread_limit,
    ]);
    let bits = c.split_distance as u32
        | (quantize(c.inner_split_alpha * 20., 31)? << 7)
        | (quantize(c.outer_split_alpha * 20. - 6., 15)? << 12)
        | (quantize(c.split_size_ratio * 100., 127)? << 16)
        | (quantize(c.thickness, 31)? << 23);
    let high = if c.version == 3 {
        b[13] & 0xf0
    } else {
        b[13] & 0xc0 | c.outline_mode << 4
    };
    b[10..14].copy_from_slice(&bits.to_le_bytes());
    b[13] |= high;
    b[14..16].copy_from_slice(&c.screen_height.to_le_bytes());
    b[0] = checksum(&b);
    Ok(render(b))
}
impl Crosshair {
    /// 仅取回原始输入，包含 v1，不根据编辑后的字段生成旧码。
    pub fn original_code(&self) -> Option<String> {
        (self.raw[1] != 0).then(|| render(self.raw))
    }
    pub fn to_model(&self, target_height: u16) -> Result<Overlay, Error> {
        if self.version == 1 {
            return Err(Error::Legacy);
        }
        let k = if target_height > 0 && self.screen_height > 0 {
            target_height as f32 / self.screen_height as f32
        } else {
            1.
        };
        let shape = match self.style {
            6 => Shape::Dot,
            1 | 3 => Shape::Circle,
            _ if self.t_style_enabled => Shape::T,
            _ => Shape::Cross,
        };
        Ok(Overlay {
            shape,
            // 我们的圆环大小就是半径，不另算空隙
            size: match shape {
                Shape::Circle => ((self.gap + self.length) * k).round_ties_even(),
                _ => (self.length * k).round_ties_even(),
            }
            .max(1.),
            gap: (self.gap * k).round_ties_even(),
            thickness: (self.thickness * k).round_ties_even().max(1.),
            outline: if self.outline_mode > 0 { 1. } else { 0. },
            color: format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue),
            opacity: self.alpha as f32 / 255.,
            dot: self.center_dot_enabled && shape != Shape::Dot,
            ..Default::default()
        })
    }
    pub fn from_model(m: &Overlay, screen_height: u16) -> Result<Self, Error> {
        let hex = m
            .color
            .strip_prefix('#')
            .filter(|x| x.len() == 6 && x.bytes().all(|v| v.is_ascii_hexdigit()))
            .ok_or(Error::Range)?;
        let rgb = u32::from_str_radix(hex, 16).map_err(|_| Error::Range)?;
        if !m.outline.is_finite() || m.outline < 0. {
            return Err(Error::Range);
        }
        Ok(Self {
            version: 4,
            style: match m.shape {
                Shape::Custom => return Err(Error::Custom),
                Shape::Dot => 6,
                Shape::Circle => 3,
                _ => 4,
            },
            follow_recoil: false,
            center_dot_enabled: m.dot,
            t_style_enabled: m.shape == Shape::T,
            red: (rgb >> 16) as u8,
            green: (rgb >> 8) as u8,
            blue: rgb as u8,
            alpha: quantize(m.opacity * 255., 255)? as u8,
            gap: match m.shape {
                Shape::Circle => 0.,
                _ => quantize(m.gap, 255)? as f32,
            },
            length: quantize(m.size, 255)? as f32,
            thickness: quantize(m.thickness, 31)? as f32,
            dynamic_spread_limit: 255,
            split_distance: 0,
            inner_split_alpha: 1.,
            outer_split_alpha: 0.3,
            split_size_ratio: 0.,
            screen_height,
            outline_mode: (m.outline > 0.) as u8,
            legacy: None,
            raw: [0; 18],
        })
    }
}
impl TryFrom<&Overlay> for Crosshair {
    type Error = Error;
    fn try_from(m: &Overlay) -> Result<Self, Error> {
        Self::from_model(m, 0)
    }
}
impl TryFrom<&Crosshair> for Overlay {
    type Error = Error;
    fn try_from(c: &Crosshair) -> Result<Self, Error> {
        c.to_model(0)
    }
}
