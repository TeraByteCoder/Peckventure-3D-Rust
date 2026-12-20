//! Handgesetzte 5x7-Pixelschrift als GPU-Atlas (1 Draw-Call für gesamten Text!).

const FONT_DEFS: &[(char, &str)] = &[
    ('A', "01110 10001 10001 11111 10001 10001 10001"), ('B', "11110 10001 10001 11110 10001 10001 11110"),
    ('C', "01110 10001 10000 10000 10000 10001 01110"), ('D', "11110 10001 10001 10001 10001 10001 11110"),
    ('E', "11111 10000 10000 11110 10000 10000 11111"), ('F', "11111 10000 10000 11110 10000 10000 10000"),
    ('G', "01110 10001 10000 10111 10001 10001 01111"), ('H', "10001 10001 10001 11111 10001 10001 10001"),
    ('I', "111 010 010 010 010 010 111"),             ('J', "00111 00010 00010 00010 00010 10010 01100"),
    ('K', "10001 10010 10100 11000 10100 10010 10001"), ('L', "10000 10000 10000 10000 10000 10000 11111"),
    ('M', "10001 11011 10101 10101 10001 10001 10001"), ('N', "10001 10001 11001 10101 10011 10001 10001"),
    ('O', "01110 10001 10001 10001 10001 10001 01110"), ('P', "11110 10001 10001 11110 10000 10000 10000"),
    ('Q', "01110 10001 10001 10001 10101 10010 01101"), ('R', "11110 10001 10001 11110 10100 10010 10001"),
    ('S', "01111 10000 10000 01110 00001 00001 11110"), ('T', "11111 00100 00100 00100 00100 00100 00100"),
    ('U', "10001 10001 10001 10001 10001 10001 01110"), ('V', "10001 10001 10001 10001 10001 01010 00100"),
    ('W', "10001 10001 10001 10101 10101 10101 01010"), ('X', "10001 10001 01010 00100 01010 10001 10001"),
    ('Y', "10001 10001 01010 00100 00100 00100 00100"), ('Z', "11111 00001 00010 00100 01000 10000 11111"),
    ('Ä', "01010 00000 01110 10001 11111 10001 10001"), ('Ö', "01010 00000 01110 10001 10001 10001 01110"),
    ('Ü', "01010 00000 10001 10001 10001 10001 01110"),
    ('0', "01110 10011 10101 10101 11001 10001 01110"), ('1', "010 110 010 010 010 010 111"),
    ('2', "01110 10001 00001 00010 00100 01000 11111"), ('3', "11110 00001 00001 01110 00001 00001 11110"),
    ('4', "00010 00110 01010 10010 11111 00010 00010"), ('5', "11111 10000 11110 00001 00001 10001 01110"),
    ('6', "00110 01000 10000 11110 10001 10001 01110"), ('7', "11111 00001 00010 00100 01000 01000 01000"),
    ('8', "01110 10001 10001 01110 10001 10001 01110"), ('9', "01110 10001 10001 01111 00001 00010 01100"),
    ('.', "0 0 0 0 0 0 1"), (',', "00 00 00 00 00 01 10"), (':', "0 1 0 0 0 1 0"), (';', "00 01 00 00 00 01 10"),
    ('!', "1 1 1 1 1 0 1"), ('?', "01110 10001 00001 00010 00100 00000 00100"),
    ('-', "000 000 000 111 000 000 000"), ('+', "000 000 010 111 010 000 000"),
    ('/', "00001 00010 00010 00100 01000 01000 10000"), ('(', "01 10 10 10 10 10 01"), (')', "10 01 01 01 01 01 10"),
    ('\'', "1 1 0 0 0 0 0"), ('"', "101 101 000 000 000 000 000"),
    ('%', "11001 11010 00010 00100 01000 01011 10011"), ('<', "000 001 010 100 010 001 000"),
    ('>', "000 100 010 001 010 100 000"), ('=', "000 000 111 000 111 000 000"),
    ('_', "000 000 000 000 000 000 111"), ('*', "000 101 010 111 010 101 000"),
    ('#', "01010 11111 01010 01010 01010 11111 01010"), ('[', "11 10 10 10 10 10 11"),
    (']', "11 01 01 01 01 01 11"), ('·', "0 0 0 1 0 0 0"),
    ('&', "01100 10010 10100 01000 10101 10010 01101"),
    ('♥', "00000 01010 11111 11111 01110 00100 00000"), ('^', "010 101 000 000 000 000 000"),
];

#[derive(Clone, Copy)]
pub struct GlyphInfo {
    pub ch: char,
    pub x: u16,
    pub w: u8,
}

pub struct Font {
    pub glyphs: Vec<GlyphInfo>,
    pub fallback_idx: usize,
    pub atlas_w: u32,
    pub atlas_h: u32,
    pub atlas_rgba: Vec<u8>,
}

impl Default for Font {
    fn default() -> Self {
        Self::new()
    }
}

impl Font {
    pub fn new() -> Self {
        let mut x = 0u32;
        let mut glyphs = Vec::with_capacity(FONT_DEFS.len());
        let mut fallback_idx = 0;
        for &(ch, src) in FONT_DEFS {
            let rows: Vec<&str> = src.split(' ').collect();
            let w = rows[0].len() as u8;
            if ch == '?' { fallback_idx = glyphs.len(); }
            glyphs.push(GlyphInfo { ch, x: x as u16, w });
            x += w as u32 + 1;
        }
        let atlas_w = x.max(1);
        let atlas_h = 8u32; // Zeile 7 bleibt transparent als Sicherheitsabstand
        let mut atlas_rgba = vec![0u8; (atlas_w * atlas_h * 4) as usize];
        for (idx, &(_, src)) in FONT_DEFS.iter().enumerate() {
            let g = glyphs[idx];
            for (y, row) in src.split(' ').enumerate().take(7) {
                for (i, b) in row.bytes().enumerate() {
                    if b == b'1' {
                        let p = ((y as u32 * atlas_w + g.x as u32 + i as u32) * 4) as usize;
                        atlas_rgba[p] = 255;
                        atlas_rgba[p + 1] = 255;
                        atlas_rgba[p + 2] = 255;
                        atlas_rgba[p + 3] = 255;
                    }
                }
            }
        }
        Self { glyphs, fallback_idx, atlas_w, atlas_h, atlas_rgba }
    }

    #[inline]
    pub fn glyph(&self, ch: char) -> GlyphInfo {
        for g in &self.glyphs {
            if g.ch == ch { return *g; }
        }
        self.glyphs[self.fallback_idx]
    }

    pub fn prep(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                'ß' => out.push_str("SS"),
                '–' | '—' => out.push('-'),
                '…' => out.push_str("..."),
                'ä' => out.push('Ä'),
                'ö' => out.push('Ö'),
                'ü' => out.push('Ü'),
                _ => for uc in ch.to_uppercase() { out.push(uc); },
            }
        }
        out
    }

    pub fn text_w(&self, s: &str, sc: i32) -> i32 {
        let sc = sc.max(1);
        let p = Self::prep(s);
        let mut w = 0i32;
        for ch in p.chars() {
            if ch == ' ' { w += 4; continue; }
            w += self.glyph(ch).w as i32 + 1;
        }
        (w - 1).max(0) * sc
    }

    pub fn wrap(&self, s: &str, max_w: i32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for w in s.split(' ') {
            let cand = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
            if self.text_w(&cand, 1) > max_w && !cur.is_empty() {
                lines.push(cur);
                cur = w.to_string();
            } else {
                cur = cand;
            }
        }
        if !cur.is_empty() { lines.push(cur); }
        lines
    }
}
