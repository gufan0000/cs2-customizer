use engine::Engine;
use model::{Cue, GameEvent as E};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader},
    time::{Duration, Instant},
};

fn label(e: &E) -> String {
    match e {
        E::Cue { cue } => return format!("Cue.{cue:?}"),
        E::Kill { .. } => "Kill",
        E::Death => "Death",
        E::Respawn => "Respawn",
        E::Shot { .. } => "Shot",
        E::WeaponSwitched { .. } => "WeaponSwitched",
        E::ReloadStarted { .. } => "ReloadStarted",
        E::ReloadEnded { .. } => "ReloadEnded",
        E::GrenadeThrown { .. } => "GrenadeThrown",
        E::Flashed { .. } => "Flashed",
        E::HealthChanged { .. } => "HealthChanged",
        E::RoundReset => "RoundReset",
        E::MatchReset { .. } => "MatchReset",
        E::TeamChanged { .. } => "TeamChanged",
        E::Spectating { .. } => "Spectating",
        E::Connected { .. } => "Connected",
    }
    .into()
}

#[test]
#[ignore = "GSI_JSONL points to a local recording"]
fn replay() {
    let input = BufReader::new(File::open(std::env::var_os("GSI_JSONL").unwrap()).unwrap());
    let mut viewer = Engine::default();
    let mut player = Engine::default();
    let mut last = None;
    let mut expected = 0;
    let mut observed = 0;
    let mut events = Vec::new();
    let mut counts = BTreeMap::new();
    let mut elapsed = Duration::ZERO;
    let mut packets = 0;
    for line in input.lines() {
        let mut row: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let at = (row["t"].as_f64().unwrap() * 1000.).round() as u64;
        let d = &mut row["d"];
        events.clear();
        viewer.packet(at, at, d, &mut events);
        assert!(viewer.state().team.is_none());
        assert!(!events.iter().any(|e| matches!(
            e,
            E::Kill { .. }
                | E::Shot { .. }
                | E::Cue {
                    cue: Cue::Mvp | Cue::Assist | Cue::RoundWin | Cue::RoundLose
                }
        )));
        let p = &d["player"];
        if let (Some(sid), Some(kills), Some(round)) = (
            p["steamid"].as_str(),
            p["match_stats"]["kills"].as_u64(),
            d["map"]["round"].as_u64(),
        ) {
            // The demo seeks across several rounds. Only compare consecutive views of one player.
            if let Some((ref old, prev, r)) = last {
                if old == sid && (r..=r + 1).contains(&round) {
                    expected += kills.saturating_sub(prev);
                }
            }
            last = Some((sid.to_owned(), kills, round));
            d["provider"]["steamid"] = p["steamid"].clone();
        } else {
            last = None;
        }
        events.clear();
        let start = Instant::now();
        player.packet(at, at, d, &mut events);
        elapsed += start.elapsed();
        packets += 1;
        observed += events
            .iter()
            .filter(|e| matches!(e, E::Kill { .. }))
            .count() as u64;
        assert_eq!(observed, expected, "packet {packets}");
        for event in &events {
            *counts.entry(label(event)).or_insert(0u64) += 1;
        }
    }
    println!(
        "{packets} packets, {:.3} us/packet, expected kills {expected}, {counts:?}",
        elapsed.as_secs_f64() * 1e6 / packets as f64
    );
    assert!(expected > 0);
    assert_eq!(counts.get("Kill"), Some(&expected));
}
