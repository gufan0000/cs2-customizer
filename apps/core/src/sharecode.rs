//! CS2 的准心分享码（`CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx`）和我们的准心互转。
//! 编码规格参照公开实现 akiver/csgo-sharecode（MIT）：25 个字符是一个 18 字节整数的 57 进制，低位在前；
//! 第 0 字节是其余字节之和，第 1 字节是版本。2026-09 那次更新后游戏只认 3 和 4，长度都是像素。
use model::{Crosshair, CrosshairShape as S};

const ABC: &[u8] = b"ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";
const BAD: &str = "这不是准心分享码，或者抄漏了几位。它长这样：CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx";

fn bytes(code: &str) -> Option<[u8; 18]> {
    let body = code.trim().strip_prefix("CSGO")?.replace('-', "");
    if body.len() != 25 {
        return None;
    }
    let mut out = [0u8; 18];
    for c in body.bytes().rev() {
        let mut carry = ABC.iter().position(|a| *a == c)? as u32;
        for b in out.iter_mut().rev() {
            carry += u32::from(*b) * 57;
            *b = carry as u8;
            carry >>= 8;
        }
        if carry != 0 {
            return None;
        }
    }
    Some(out)
}
fn sum(b: &[u8; 18]) -> u8 {
    b[1..].iter().fold(0, |a, v| a.wrapping_add(*v))
}

/// 分享码换成准心。`height` 是玩家的屏幕高，码是别的分辨率上做的就按比例缩放
pub fn read(code: &str, now: &Crosshair, height: u32) -> Result<Crosshair, String> {
    let b = bytes(code).filter(|b| b[0] == sum(b)).ok_or(BAD)?;
    if b[1] < 3 {
        return Err("这是 CS2 九月更新之前的旧码，游戏也不认了。在游戏里重新复制一次".into());
    }
    if b[1] > 4 {
        return Err("这个分享码比软件还新，等软件更新后再试".into());
    }
    let bits = u32::from_le_bytes([b[10], b[11], b[12], b[13]]);
    let made = u32::from(u16::from_le_bytes([b[14], b[15]]));
    let k = if made > 0 && height > 0 {
        height as f32 / made as f32
    } else {
        1.0
    };
    let px = |v: u32, least: f32| (v as f32 * k).round().max(least);
    let outlined = if b[1] == 3 {
        b[2] & 0x20 != 0
    } else {
        b[13] >> 4 & 3 != 0
    };
    let mut x = Crosshair {
        shape: match b[2] & 0xf {
            6 => S::Dot,
            1 | 3 => S::Circle,
            _ if b[2] & 0x80 != 0 => S::T,
            _ => S::Cross,
        },
        color: format!("#{:02x}{:02x}{:02x}", b[3], b[4], b[5]),
        opacity: f32::from(b[6]) / 255.0,
        gap: px(b[7].into(), 0.0),
        size: px(b[8].into(), 1.0),
        thickness: px(bits >> 23 & 0x1f, 1.0),
        outline: if outlined { 1.0 } else { 0.0 },
        dot: b[2] & 0x40 != 0,
        ..now.clone()
    };
    if x.shape == S::Circle {
        // 我们的圆环大小就是半径，不另算空隙
        x.size += x.gap;
    }
    Ok(x)
}

pub fn write(x: &Crosshair, height: u32) -> Result<String, String> {
    let style = match x.shape {
        S::Custom => return Err("自己画的准心没法变成分享码，游戏只认十字、圆和点".into()),
        S::Dot => 6,
        S::Circle => 3,
        S::Cross | S::T => 4,
    };
    let [r, g, bl] = [1, 3, 5].map(|i| {
        x.color
            .get(i..i + 2)
            .and_then(|v| u8::from_str_radix(v, 16).ok())
            .unwrap_or(255)
    });
    let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    let (gap, size) = if x.shape == S::Circle {
        (0.0, x.size)
    } else {
        (x.gap, x.size)
    };
    // 里圈不透明度 20 档拉满，外圈存最低档，粗细最多 31
    let bits = 20 << 7 | (x.thickness.round().clamp(1.0, 31.0) as u32) << 23;
    let mut b = [0u8; 18];
    b[1] = 4;
    b[2] = style | u8::from(x.dot) << 6 | u8::from(x.shape == S::T) << 7;
    b[3..7].copy_from_slice(&[r, g, bl, byte(x.opacity * 255.0)]);
    b[7..10].copy_from_slice(&[byte(gap), byte(size), 255]);
    b[10..14].copy_from_slice(&bits.to_le_bytes());
    b[13] |= u8::from(x.outline > 0.0) << 4;
    b[14..16].copy_from_slice(&(height.min(65535) as u16).to_le_bytes());
    b[0] = sum(&b);
    let mut out = String::from("CSGO");
    for i in 0..25 {
        if i % 5 == 0 {
            out.push('-');
        }
        let mut rest = 0u32;
        for v in &mut b {
            rest = rest << 8 | u32::from(*v);
            *v = (rest / 57) as u8;
            rest %= 57;
        }
        out.push(ABC[rest as usize] as char);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_codes() {
        // 样例取自公开实现的测试，数值和旧版对过
        let x = Crosshair::default();
        let a = read("CSGO-hLbCn-69VT6-Bok83-9MOqW-SWzwQ", &x, 0).unwrap();
        assert_eq!(
            (a.color.as_str(), a.gap, a.size, a.thickness),
            ("#32fa32", 4.0, 8.0, 2.0)
        );
        let again = write(&a, 1080).unwrap();
        assert_eq!(read(&again, &x, 1080).unwrap(), a);
        // 1080 屏上做的点，在 1440 屏上放大
        let dot = read("CSGO-MnUCC-89iG7-2cVar-wy7Yn-amCpF", &x, 1440).unwrap();
        assert_eq!((dot.shape, dot.thickness), (S::Dot, 4.0));
    }
    #[test]
    fn round_trip_and_bad_codes() {
        for shape in [S::Cross, S::T, S::Circle, S::Dot] {
            let x = Crosshair {
                shape,
                gap: if shape == S::Circle { 0.0 } else { 4.0 },
                color: "#12fe07".into(),
                ..Default::default()
            };
            let code = write(&x, 1440).unwrap();
            assert_eq!(read(&format!("  {code}\n"), &x, 1440).unwrap(), x);
        }
        for bad in [
            "",
            "CSGO",
            "CSGO-AAAAA-AAAAA-AAAAA-AAAAA-AAAAB",
            "随便一句话",
        ] {
            assert!(read(bad, &Crosshair::default(), 1080).is_err(), "{bad}");
        }
    }
}
