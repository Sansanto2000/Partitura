//! Modelo de la partitura: una melodía en un pentagrama.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Ticks de una redonda. Divisible para puntillos y tresillos hasta semicorchea.
pub const WHOLE: u32 = 192;
pub const MAX_EVENTS: usize = 6000;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Clef {
    #[default]
    Treble,
    Bass,
}

impl Clef {
    /// Altura diatónica (octava * 7 + grado, do = 0) de la línea superior.
    pub fn top(self) -> i32 {
        match self {
            Clef::Treble => 38, // fa5
            Clef::Bass => 26,   // la3
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Pitch {
    /// Octava * 7 + grado (do = 0). El do central es 28.
    pub d: i32,
    /// Alteración real que suena: -2..=2.
    #[serde(default)]
    pub alter: i8,
}

impl Pitch {
    pub fn midi(self) -> i32 {
        const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        (self.d.div_euclid(7) + 1) * 12 + SEMIS[self.d.rem_euclid(7) as usize] + self.alter as i32
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Event {
    /// `None` es un silencio.
    #[serde(default)]
    pub pitch: Option<Pitch>,
    /// 1, 2, 4, 8 o 16.
    pub dur: u8,
    #[serde(default)]
    pub dot: bool,
    #[serde(default)]
    pub triplet: bool,
    /// Ligada a la nota siguiente.
    #[serde(default)]
    pub tie: bool,
    #[serde(default)]
    pub chord: String,
    #[serde(default)]
    pub lyric: String,
    #[serde(default)]
    pub repeat_start: bool,
    #[serde(default)]
    pub repeat_end: bool,
}

impl Event {
    pub fn ticks(&self) -> u32 {
        let mut t = WHOLE / self.dur as u32;
        if self.dot {
            t = t * 3 / 2;
        }
        if self.triplet {
            t = t * 2 / 3;
        }
        t
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Score {
    pub title: String,
    pub composer: String,
    pub clef: Clef,
    /// Armadura: positivo sostenidos, negativo bemoles.
    pub key: i8,
    pub beats: u8,
    pub beat_unit: u8,
    pub tempo: u16,
    pub events: Vec<Event>,
}

impl Default for Score {
    fn default() -> Self {
        Score {
            title: String::new(),
            composer: String::new(),
            clef: Clef::Treble,
            key: 0,
            beats: 4,
            beat_unit: 4,
            tempo: 90,
            events: Vec::new(),
        }
    }
}

/// Alteración que la armadura impone a un grado (0 = do).
pub fn key_alter(key: i8, d: i32) -> i8 {
    const SHARPS: [i32; 7] = [3, 0, 4, 1, 5, 2, 6]; // fa do sol re la mi si
    let step = d.rem_euclid(7);
    let pos = SHARPS.iter().position(|&s| s == step).unwrap() as i8;
    if key > 0 && pos < key {
        1
    } else if key < 0 && 6 - pos < -key {
        -1
    } else {
        0
    }
}

pub struct Measure {
    pub start: usize,
    pub end: usize,
    pub ticks: u32,
}

impl Score {
    pub fn measure_ticks(&self) -> u32 {
        WHOLE * self.beats as u32 / self.beat_unit as u32
    }

    /// Reparte los eventos en compases. Siempre hay al menos uno.
    pub fn measures(&self) -> Vec<Measure> {
        let cap = self.measure_ticks();
        let mut out = Vec::new();
        let (mut start, mut ticks) = (0, 0);
        for (i, e) in self.events.iter().enumerate() {
            if e.repeat_start && i > start {
                out.push(Measure { start, end: i, ticks });
                (start, ticks) = (i, 0);
            }
            ticks += e.ticks();
            if ticks >= cap || e.repeat_end {
                out.push(Measure { start, end: i + 1, ticks });
                (start, ticks) = (i + 1, 0);
            }
        }
        if start < self.events.len() || out.is_empty() {
            out.push(Measure { start, end: self.events.len(), ticks });
        }
        out
    }

    /// `Greater` si al compás le sobran figuras, `Less` si le faltan.
    /// La anacrusa inicial, el compás en curso y los cortados por repeticiones pueden ir incompletos.
    pub fn measure_balance(&self, measures: &[Measure], i: usize) -> Ordering {
        let m = &measures[i];
        let cut = |k: usize| self.events.get(k).map_or((false, false), |e| (e.repeat_start, e.repeat_end));
        match m.ticks.cmp(&self.measure_ticks()) {
            Ordering::Less if i == 0 || i + 1 == measures.len() || cut(m.start).0 || cut(m.end - 1).1 => Ordering::Equal,
            other => other,
        }
    }

    /// Corrige valores fuera de rango de un archivo ajeno.
    pub fn sanitize(&mut self) {
        self.key = self.key.clamp(-7, 7);
        self.beats = self.beats.clamp(1, 16);
        if ![2, 4, 8, 16].contains(&self.beat_unit) {
            self.beat_unit = 4;
        }
        self.tempo = self.tempo.clamp(30, 300);
        truncate(&mut self.title, 120);
        truncate(&mut self.composer, 120);
        self.events.truncate(MAX_EVENTS);
        for e in &mut self.events {
            if ![1, 2, 4, 8, 16].contains(&e.dur) {
                e.dur = 4;
            }
            if let Some(p) = &mut e.pitch {
                p.d = p.d.clamp(7, 55);
                p.alter = p.alter.clamp(-2, 2);
            } else {
                e.tie = false;
            }
            truncate(&mut e.chord, 16);
            truncate(&mut e.lyric, 32);
        }
    }
}

pub fn truncate(s: &mut String, chars: usize) {
    if let Some((i, _)) = s.char_indices().nth(chars) {
        s.truncate(i);
    }
}
