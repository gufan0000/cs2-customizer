//! 武器表。`id` 是旧版素材目录和旧配置里用的内部名，不能改。
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum WeaponClass {
    Pistol,
    Smg,
    Rifle,
    Sniper,
    Shotgun,
    MachineGun,
    Taser,
    Knife,
    Grenade,
    C4,
}

#[derive(Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Weapon {
    pub id: &'static str,
    /// 界面上的名字
    pub name: &'static str,
    /// GSI 里的名字
    pub gsi: &'static str,
    pub class: WeaponClass,
    /// 游戏的射击间隔。枪声判定和补发都从它算，没有枪声的填 0
    pub period_ms: u16,
    pub auto: bool,
}

const fn w(
    id: &'static str,
    name: &'static str,
    gsi: &'static str,
    class: WeaponClass,
    period_ms: u16,
    auto: bool,
) -> Weapon {
    Weapon {
        id,
        name,
        gsi,
        class,
        period_ms,
        auto,
    }
}

use WeaponClass::*;
/// 顺序就是界面上的顺序
pub static WEAPONS: &[Weapon] = &[
    w("glock", "Glock-18", "weapon_glock", Pistol, 150, false),
    w("usp", "USP-S", "weapon_usp_silencer", Pistol, 170, false),
    w("hkp2000", "P2000", "weapon_hkp2000", Pistol, 170, false),
    w("p250", "P250", "weapon_p250", Pistol, 150, false),
    w("fiveseven", "FN57", "weapon_fiveseven", Pistol, 150, false),
    w("cz75a", "CZ75", "weapon_cz75a", Pistol, 100, true),
    w("elite", "双持贝瑞塔", "weapon_elite", Pistol, 120, false),
    w("deagle", "沙漠之鹰", "weapon_deagle", Pistol, 224, false),
    w("revolver", "R8", "weapon_revolver", Pistol, 300, false),
    w("tec9", "Tec-9", "weapon_tec9", Pistol, 120, false),
    w("mac10", "MAC-10", "weapon_mac10", Smg, 75, true),
    w("mp9", "MP9", "weapon_mp9", Smg, 70, true),
    w("mp7", "MP7", "weapon_mp7", Smg, 80, true),
    w("ump45", "UMP-45", "weapon_ump45", Smg, 90, true),
    w("p90", "P90", "weapon_p90", Smg, 70, true),
    w("bizon", "PP-野牛", "weapon_bizon", Smg, 80, true),
    w("mp5sd", "MP5-SD", "weapon_mp5sd", Smg, 80, true),
    w("ak47", "AK-47", "weapon_ak47", Rifle, 100, true),
    w("m4a1", "M4A4", "weapon_m4a1", Rifle, 90, true),
    w(
        "m4a1_silencer",
        "M4A1-S",
        "weapon_m4a1_silencer",
        Rifle,
        100,
        true,
    ),
    w("famas", "法玛斯", "weapon_famas", Rifle, 90, true),
    w("galilar", "加利尔", "weapon_galilar", Rifle, 90, true),
    w("aug", "AUG", "weapon_aug", Rifle, 100, true),
    w("sg556", "SG 553", "weapon_sg556", Rifle, 110, true),
    w("awp", "AWP", "weapon_awp", Sniper, 1463, false),
    w("ssg08", "SSG 08", "weapon_ssg08", Sniper, 1250, false),
    w("scar20", "SCAR-20", "weapon_scar20", Sniper, 250, false),
    w("g3sg1", "G3SG1", "weapon_g3sg1", Sniper, 250, false),
    w("nova", "新星", "weapon_nova", Shotgun, 882, false),
    w("xm1014", "XM1014", "weapon_xm1014", Shotgun, 350, false),
    w("mag7", "MAG-7", "weapon_mag7", Shotgun, 850, false),
    w(
        "sawedoff",
        "截短霰弹枪",
        "weapon_sawedoff",
        Shotgun,
        850,
        false,
    ),
    w("m249", "M249", "weapon_m249", MachineGun, 80, true),
    w("negev", "内格夫", "weapon_negev", MachineGun, 75, true),
    w("taser", "宙斯", "weapon_taser", Taser, 800, false),
    w("knife", "匕首", "weapon_knife", Knife, 0, false),
    w("hegrenade", "手雷", "weapon_hegrenade", Grenade, 0, false),
    w("molotov", "燃烧瓶", "weapon_molotov", Grenade, 0, false),
    w(
        "incgrenade",
        "燃烧弹",
        "weapon_incgrenade",
        Grenade,
        0,
        false,
    ),
    w("flashbang", "闪光弹", "weapon_flashbang", Grenade, 0, false),
    w(
        "smokegrenade",
        "烟雾弹",
        "weapon_smokegrenade",
        Grenade,
        0,
        false,
    ),
    w("decoy", "诱饵弹", "weapon_decoy", Grenade, 0, false),
    w("c4", "C4", "weapon_c4", C4, 0, false),
];

impl Weapon {
    pub fn is_gun(&self) -> bool {
        self.period_ms > 0
    }

    pub fn by_id(id: &str) -> Option<&'static Weapon> {
        WEAPONS.iter().find(|w| w.id == id)
    }

    /// 刀的皮肤名各不相同（`weapon_knife_karambit`、`weapon_bayonet`），一律算「匕首」
    pub fn by_gsi(gsi: &str) -> Option<&'static Weapon> {
        if gsi.starts_with("weapon_knife") || gsi == "weapon_bayonet" {
            return Weapon::by_id("knife");
        }
        WEAPONS.iter().find(|w| w.gsi == gsi)
    }
}
