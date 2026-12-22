use model::{GunSound, Weapon, WeaponClass::*};

#[derive(Clone, Debug)]
pub struct Duck {
    peak: (f32, u32),
    pub to: f32,
    pub hold_ms: u32,
    pub attack_ms: u32,
    pub release_ms: u32,
}

struct Shape {
    level: f64,
    peak: f64,
    peak_ms: u32,
    release: f64,
}
struct Profile {
    hold: u32,
    single: Shape,
    burst: Shape,
    extend: f64,
}
fn shape((level, peak, peak_ms, release): (f64, f64, u32, f64)) -> Shape {
    Shape {
        level,
        peak,
        peak_ms,
        release,
    }
}
fn profile(id: &str) -> Profile {
    let weapon = Weapon::by_id(id);
    // 保持时间，单发/扫射各自的（持续比例、峰值比例、峰值时长、恢复倍率），扫射保持倍率。
    let (hold, single, burst, extend) = match id {
        "usp" => (200, (0.68, 0.36, 48, 1.22), (0.50, 0.26, 28, 1.95), 1.34),
        "deagle" => (400, (0.74, 0.44, 60, 1.24), (0.54, 0.30, 40, 1.82), 1.24),
        "revolver" => (400, (0.90, 0.52, 70, 1.20), (0.76, 0.44, 48, 1.38), 1.12),
        "awp" => (500, (1.00, 0.54, 78, 1.05), (0.92, 0.46, 54, 1.18), 1.10),
        "ssg08" => (400, (0.96, 0.54, 82, 1.08), (0.88, 0.46, 58, 1.20), 1.10),
        "scar20" | "g3sg1" => (400, (0.68, 0.34, 44, 1.30), (0.48, 0.24, 24, 2.00), 1.36),
        "nova" => (300, (0.94, 0.52, 72, 1.08), (0.82, 0.42, 46, 1.22), 1.10),
        "mag7" | "sawedoff" => (300, (0.90, 0.50, 60, 1.10), (0.76, 0.40, 36, 1.30), 1.15),
        _ => match weapon.map(|w| w.class) {
            Some(Pistol) => (
                if matches!(id, "cz75a" | "elite") {
                    180
                } else {
                    200
                },
                (0.70, 0.38, 46, 1.24),
                (0.52, 0.28, 26, 1.90),
                1.30,
            ),
            Some(Smg) => (
                if matches!(id, "p90" | "bizon") {
                    220
                } else {
                    200
                },
                (0.62, 0.30, 34, 1.36),
                (0.42, 0.20, 20, 2.10),
                1.42,
            ),
            Some(Rifle) => (240, (0.70, 0.36, 40, 1.28), (0.48, 0.22, 24, 2.00), 1.38),
            Some(Shotgun) => (240, (0.92, 0.52, 68, 1.10), (0.78, 0.42, 40, 1.26), 1.12),
            Some(MachineGun) => (220, (0.58, 0.26, 30, 1.48), (0.38, 0.18, 18, 2.20), 1.50),
            _ => (350, (0.96, 0.50, 70, 1.12), (0.84, 0.42, 42, 1.26), 1.10),
        },
    };
    let mut burst = shape(burst);
    // 自动枪扫射时保持原声节奏，不让每包都触发一次深压。
    if weapon.is_some_and(|w| w.auto) {
        burst.level = 1.10;
        burst.peak = 1.10
    }
    Profile {
        hold,
        single: shape(single),
        burst,
        extend,
    }
}
impl Profile {
    fn select(&self, burst: bool) -> &Shape {
        if burst {
            &self.burst
        } else {
            &self.single
        }
    }
}
impl Duck {
    pub(crate) fn peak(&self) -> (f32, u32) {
        self.peak
    }
    pub fn death(s: &GunSound, sound: bool) -> Self {
        let scale = if sound { 1.6 } else { 1.15 };
        Self {
            peak: (0., if sound { 60 } else { 0 }),
            to: if sound {
                (s.duck_to * 0.45).clamp(0.05, 0.12)
            } else {
                0.
            },
            hold_ms: if sound { 300 } else { 260 },
            attack_ms: 0,
            release_ms: (f64::from(s.duck_release_ms) * scale)
                .round_ties_even()
                .min(2000.) as u32,
        }
    }
}
/// 调用方按 on / duck 开关决定是否发出 shot。
pub fn duck_for(weapon: &str, s: &GunSound, burst: bool) -> Duck {
    let p = profile(weapon);
    let t = s.per_weapon_duck.get(weapon);
    let base = t.and_then(|v| v.to).unwrap_or(s.duck_to).clamp(0., 1.);
    let hold = t.and_then(|v| v.hold_ms).unwrap_or(p.hold);
    let shape = p.select(burst);
    let to = (base as f64 * shape.level).min(1.) as f32;
    Duck {
        peak: (to * (shape.peak / shape.level) as f32, shape.peak_ms),
        to,
        hold_ms: if burst {
            (hold as f64 * p.extend).round() as u32
        } else {
            hold
        },
        attack_ms: s.duck_attack_ms.min(2000),
        release_ms: ((s.duck_release_ms.min(2000) as f64 * shape.release) as u32).min(2000),
    }
}

#[test]
fn death_envelope() {
    let mut s = GunSound::default();
    let d = Duck::death(&s, true);
    assert_eq!((d.peak(), d.hold_ms, d.release_ms), ((0., 60), 300, 192));
    assert!((d.to - 0.081).abs() < 0.00001);
    let d = Duck::death(&s, false);
    assert_eq!((d.to, d.hold_ms, d.release_ms), (0., 260, 138));
    s.duck_to = 1.;
    s.duck_release_ms = 2000;
    let d = Duck::death(&s, true);
    assert_eq!((d.to, d.release_ms), (0.12, 2000));
    s.duck_to = 0.;
    assert_eq!(Duck::death(&s, true).to, 0.05);
}
