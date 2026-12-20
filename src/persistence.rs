//! Persistenz (JSON-Spielstand + RLE-Base64-Welt + Einstellungen) unter `~/.local/share/peckventure-3d-rs/`.

use crate::game::{GameSettings, GameState, Slot, Stats};
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
struct SaveData {
    version: u32,
    seed: u32,
    spawn: [i32; 3],
    rooms: Vec<[i32; 5]>,
    world_rle: String,
    time: f32,
    day: u32,
    play_secs: f32,
    won: bool,
    kills: u32,
    quest: usize,
    bosses: [bool; 4],
    ach_done: Vec<String>,
    stats: Stats,
    px: f32,
    py: f32,
    pz: f32,
    hp: i32,
    maxhp: i32,
    beak: usize,
    armor: usize,
    wings: usize,
    player_spawn: [i32; 3],
    inv: Vec<Option<Slot>>,
    kuno_pos: [f32; 3],
}

fn dir() -> PathBuf {
    let mut p = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    p.push("peckventure-3d-rs");
    p
}

pub fn save_path() -> PathBuf {
    dir().join("save.json")
}

pub fn settings_path() -> PathBuf {
    dir().join("settings.json")
}

pub fn has_save() -> bool {
    save_path().exists()
}

pub fn load_settings() -> GameSettings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(s: &GameSettings) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(settings_path(), json);
    }
}

pub fn save_game(world: &World, gs: &GameState) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let data = SaveData {
        version: 1,
        seed: world.seed,
        spawn: world.spawn,
        rooms: world.rooms.clone(),
        world_rle: world.serialize(),
        time: gs.time,
        day: gs.day,
        play_secs: gs.play_secs,
        won: gs.won,
        kills: gs.kills,
        quest: gs.quest,
        bosses: gs.bosses,
        ach_done: gs.ach_done.iter().map(|s| s.to_string()).collect(),
        stats: gs.stats.clone(),
        px: gs.player.x,
        py: gs.player.y,
        pz: gs.player.z,
        hp: gs.player.hp,
        maxhp: gs.player.maxhp,
        beak: gs.player.beak,
        armor: gs.player.armor,
        wings: gs.player.wings,
        player_spawn: gs.player.spawn,
        inv: gs.player.inv.to_vec(),
        kuno_pos: [gs.kuno.x, gs.kuno.y, gs.kuno.z],
    };
    let json = serde_json::to_string(&data).map_err(|e| e.to_string())?;
    std::fs::write(save_path(), json).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_game(world: &mut World, gs: &mut GameState) -> Result<(), String> {
    let raw = std::fs::read_to_string(save_path()).map_err(|e| e.to_string())?;
    let data: SaveData = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    world.deserialize(&data.world_rle, data.seed, data.spawn, data.rooms)?;
    gs.time = data.time;
    gs.day = data.day;
    gs.play_secs = data.play_secs;
    gs.won = data.won;
    gs.kills = data.kills;
    gs.quest = data.quest;
    gs.bosses = data.bosses;
    gs.ach_done.clear();
    for id in &data.ach_done {
        for def in &crate::data::achievements::ACHIEVEMENTS {
            if def.id == id {
                gs.ach_done.insert(def.id);
            }
        }
    }
    gs.stats = data.stats;
    gs.player.x = data.px;
    gs.player.y = data.py;
    gs.player.z = data.pz;
    gs.player.hp = data.hp;
    gs.player.maxhp = data.maxhp;
    gs.player.beak = data.beak.min(4);
    gs.player.armor = data.armor.min(3);
    gs.player.wings = data.wings.min(2);
    gs.player.spawn = data.player_spawn;
    for (i, s) in data.inv.into_iter().take(40).enumerate() {
        gs.player.inv[i] = s;
    }
    gs.kuno.x = data.kuno_pos[0];
    gs.kuno.y = data.kuno_pos[1];
    gs.kuno.z = data.kuno_pos[2];
    crate::game::player::refresh_player_model_colors(&mut gs.player);
    gs.cam.cx = gs.player.x;
    gs.cam.cy = gs.player.y + 0.5;
    gs.cam.cz = gs.player.z;
    gs.map_dirty = true;
    Ok(())
}
