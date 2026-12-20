//! Tastatur-, Maus- (inkl. Raw-Delta-Look) und Gamepad-Eingabe für Peckventure 3D.

use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    A, D, W, S, Q, F, E, I, M, V, C, T,
    Space, Tab, Escape, Enter, F3, F4,
    ShiftLeft, ShiftRight,
    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
}

impl Key {
    pub fn digit(i: usize) -> Key {
        match i % 10 {
            0 => Key::Digit0, 1 => Key::Digit1, 2 => Key::Digit2, 3 => Key::Digit3, 4 => Key::Digit4,
            5 => Key::Digit5, 6 => Key::Digit6, 7 => Key::Digit7, 8 => Key::Digit8, _ => Key::Digit9,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Input {
    held: HashSet<Key>,
    pressed: HashSet<Key>,
    pad_owned: HashSet<Key>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub look_dx: f32,
    pub look_dy: f32,
    pub mouse_l: bool,
    pub mouse_r: bool,
    pub mouse_m: bool,
    pub mouse_lp: bool,
    pub mouse_rp: bool,
    pub mouse_mp: bool,
    pub wheel: i32,
    pub pad_active: bool,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            held: HashSet::new(),
            pressed: HashSet::new(),
            pad_owned: HashSet::new(),
            mouse_x: -99.0,
            mouse_y: -99.0,
            look_dx: 0.0,
            look_dy: 0.0,
            mouse_l: false,
            mouse_r: false,
            mouse_m: false,
            mouse_lp: false,
            mouse_rp: false,
            mouse_mp: false,
            wheel: 0,
            pad_active: false,
        }
    }
}

impl Input {
    pub fn set_key(&mut self, k: Key, down: bool) {
        if down {
            if !self.held.contains(&k) { self.pressed.insert(k); }
            self.held.insert(k);
        } else {
            self.held.remove(&k);
        }
    }

    pub fn set_pad_key(&mut self, k: Key, down: bool) {
        if down {
            if !self.held.contains(&k) { self.pressed.insert(k); }
            self.held.insert(k);
            self.pad_owned.insert(k);
        } else if self.pad_owned.remove(&k) {
            self.held.remove(&k);
        }
    }

    pub fn press_key(&mut self, k: Key) { self.pressed.insert(k); }
    #[inline]
    pub fn down(&self, k: Key) -> bool { self.held.contains(&k) }
    #[inline]
    pub fn just_pressed(&self, k: Key) -> bool { self.pressed.contains(&k) }
    #[inline]
    pub fn shift(&self) -> bool { self.down(Key::ShiftLeft) || self.down(Key::ShiftRight) }

    pub fn clear_all(&mut self) {
        self.held.clear();
        self.pressed.clear();
        self.pad_owned.clear();
        self.mouse_l = false;
        self.mouse_r = false;
        self.mouse_m = false;
    }

    pub fn set_mouse_btn(&mut self, btn: u8, down: bool) {
        match btn {
            0 => { if down && !self.mouse_l { self.mouse_lp = true; } self.mouse_l = down; }
            1 => { if down && !self.mouse_r { self.mouse_rp = true; } self.mouse_r = down; }
            2 => { if down && !self.mouse_m { self.mouse_mp = true; } self.mouse_m = down; }
            _ => {}
        }
    }

    pub fn end_tick(&mut self) {
        self.pressed.clear();
        self.mouse_lp = false;
        self.mouse_rp = false;
        self.mouse_mp = false;
        self.wheel = 0;
    }

    pub fn save_edges(&self) -> (bool, bool, bool, i32) {
        (self.mouse_lp, self.mouse_rp, self.mouse_mp, self.wheel)
    }

    pub fn restore_edges(&mut self, e: (bool, bool, bool, i32)) {
        self.mouse_lp = e.0; self.mouse_rp = e.1; self.mouse_mp = e.2; self.wheel = e.3;
    }

    pub fn clear_edges(&mut self) {
        self.mouse_lp = false; self.mouse_rp = false; self.mouse_mp = false; self.wheel = 0;
    }

    #[inline]
    pub fn in_rect(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.mouse_x >= x && self.mouse_x < x + w && self.mouse_y >= y && self.mouse_y < y + h
    }
}
