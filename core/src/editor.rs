//! Estado de edición: selección, portapapeles e historial.

use crate::model::*;
use serde::Deserialize;

const HISTORY: usize = 200;

#[derive(Deserialize, Debug)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// Inserta una nota por grado (0 = do); la octava se elige cerca de la anterior.
    Note { step: i32 },
    /// Inserta o mueve a una altura exacta (clic sobre el pentagrama).
    Place { d: i32, at: usize },
    Rest,
    Delete,
    Backspace,
    Duration { dur: u8 },
    Dot,
    Triplet,
    Tie,
    Accidental { alter: i8 },
    Move { steps: i32 },
    Cursor { delta: i32, extend: bool },
    Select {
        index: Option<usize>,
        #[serde(default)]
        extend: bool,
    },
    SelectAll,
    RepeatStart,
    RepeatEnd,
    Text { field: String, value: String },
    Meta { key: Option<i8>, beats: Option<u8>, beat_unit: Option<u8>, tempo: Option<u16>, clef: Option<Clef> },
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    New,
    /// `fresh` descarta el historial (al recuperar el autoguardado).
    Load {
        score: Box<Score>,
        #[serde(default)]
        fresh: bool,
    },
    Render,
}

#[derive(Default)]
pub struct Editor {
    pub score: Score,
    /// (ancla, cabeza). `None`: el cursor está al final.
    pub sel: Option<(usize, usize)>,
    /// Figura que se usará en la próxima nota.
    pub dur: u8,
    pub dot: bool,
    pub triplet: bool,
    clipboard: Vec<Event>,
    undo: Vec<(Score, Option<(usize, usize)>)>,
    redo: Vec<(Score, Option<(usize, usize)>)>,
    /// Campo de texto en edición, para agrupar pulsaciones en un solo paso.
    typing: Option<(String, Option<usize>)>,
}

impl Editor {
    pub fn new() -> Self {
        Editor { dur: 4, ..Default::default() }
    }

    pub fn range(&self) -> Option<(usize, usize)> {
        self.sel.map(|(a, h)| (a.min(h), a.max(h) + 1))
    }

    pub fn head(&self) -> Option<usize> {
        self.sel.map(|s| s.1)
    }

    fn snapshot(&mut self) {
        self.undo.push((self.score.clone(), self.sel));
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn select_one(&mut self, i: usize) {
        self.sel = Some((i, i));
        let e = &self.score.events[i];
        (self.dur, self.dot, self.triplet) = (e.dur, e.dot, e.triplet);
    }

    fn insert(&mut self, at: usize, pitch: Option<Pitch>) {
        if self.score.events.len() >= MAX_EVENTS {
            return;
        }
        self.snapshot();
        let e = Event {
            pitch,
            dur: self.dur,
            dot: self.dot,
            triplet: self.triplet,
            tie: false,
            chord: String::new(),
            lyric: String::new(),
            repeat_start: false,
            repeat_end: false,
        };
        let at = at.min(self.score.events.len());
        self.score.events.insert(at, e);
        // Al escribir al final, el cursor sigue al final: la figura que se elija es para la próxima.
        self.sel = (at + 1 < self.score.events.len()).then_some((at, at));
        self.dot = false;
    }

    /// Altura más cercana a la nota anterior para el grado pedido.
    fn nearest(&self, step: i32, at: usize) -> i32 {
        let prev = self.score.events[..at.min(self.score.events.len())]
            .iter()
            .rev()
            .find_map(|e| e.pitch)
            .map(|p| p.d)
            .unwrap_or(self.score.clef.top() - 5);
        let base = prev - prev.rem_euclid(7) + step;
        *[base - 7, base, base + 7].iter().min_by_key(|&&d| (d - prev).abs()).unwrap()
    }

    /// Alteración vigente en la posición: la última del compás o la armadura.
    fn alter_at(&self, d: i32, at: usize) -> i8 {
        let m = self.score.measures();
        let start = m.iter().rev().find(|m| m.start <= at).map_or(0, |m| m.start);
        // Si `at` abre un compás nuevo, no hereda nada del anterior.
        let full = m.iter().any(|m| m.end == at && m.ticks >= self.score.measure_ticks());
        let from = if full { at } else { start };
        self.score.events[from..at]
            .iter()
            .rev()
            .filter_map(|e| e.pitch)
            .find(|p| p.d == d)
            .map_or_else(|| key_alter(self.score.key, d), |p| p.alter)
    }

    fn each_selected(&mut self, f: impl Fn(&mut Event)) -> bool {
        let Some((a, b)) = self.range() else { return false };
        self.snapshot();
        self.score.events[a..b].iter_mut().for_each(f);
        true
    }

    /// Modifica la selección o, con el cursor al final, la última figura.
    fn each_target(&mut self, f: impl Fn(&mut Event)) {
        if !self.each_selected(&f) && !self.score.events.is_empty() {
            self.snapshot();
            f(self.score.events.last_mut().unwrap());
        }
    }

    fn remove_selected(&mut self, backwards: bool) {
        let n = self.score.events.len();
        match self.range() {
            Some((a, b)) => {
                self.snapshot();
                self.score.events.drain(a..b);
                let left = self.score.events.len();
                let next = if backwards { a.checked_sub(1).or((left > 0).then_some(0)) } else { (a < left).then_some(a) };
                self.sel = next.map(|i| (i, i));
            }
            None if backwards && n > 0 => {
                self.snapshot();
                self.score.events.pop();
            }
            None => {}
        }
    }

    /// Compás que contiene la selección (o el último).
    fn current_measure(&self) -> Option<(usize, usize)> {
        let i = self.head().or_else(|| self.score.events.len().checked_sub(1))?;
        self.score.measures().iter().find(|m| m.start <= i && i < m.end).map(|m| (m.start, m.end))
    }

    pub fn apply(&mut self, cmd: Command) {
        use Command::*;
        if !matches!(cmd, Text { .. } | Render) {
            self.typing = None;
        }
        let n = self.score.events.len();
        match cmd {
            Note { step } => {
                let at = self.head().map_or(n, |h| h + 1);
                let d = self.nearest(step.rem_euclid(7), at).clamp(7, 55);
                let alter = self.alter_at(d, at);
                self.insert(at, Some(Pitch { d, alter }));
            }
            Place { d, at } => {
                let at = at.min(n);
                let d = d.clamp(7, 55);
                let alter = self.alter_at(d, at);
                self.insert(at, Some(Pitch { d, alter }));
            }
            Rest => {
                let at = self.head().map_or(n, |h| h + 1);
                self.insert(at, None);
            }
            Delete => self.remove_selected(false),
            Backspace => self.remove_selected(true),
            Duration { dur } if [1, 2, 4, 8, 16].contains(&dur) => {
                self.dur = dur;
                self.dot = false;
                self.each_selected(|e| {
                    e.dur = dur;
                    e.dot = false;
                });
            }
            Duration { .. } => {}
            Dot => {
                let v = self.head().map_or(!self.dot, |h| !self.score.events[h].dot);
                self.dot = v;
                self.each_selected(|e| e.dot = v);
            }
            Triplet => {
                let v = self.head().map_or(!self.triplet, |h| !self.score.events[h].triplet);
                self.triplet = v;
                self.each_selected(|e| e.triplet = v);
            }
            Tie => {
                let Some(i) = self.head().or_else(|| n.checked_sub(1)) else { return };
                let Some(p) = self.score.events[i].pitch else { return };
                self.snapshot();
                let v = !self.score.events[i].tie;
                self.score.events[i].tie = v;
                if v {
                    // Ligar la última nota agrega su continuación.
                    if i + 1 == n {
                        let mut next = self.score.events[i].clone();
                        next.tie = false;
                        next.chord.clear();
                        next.lyric.clear();
                        next.repeat_start = false;
                        next.repeat_end = false;
                        self.score.events.push(next);
                        self.sel = None;
                    } else if let Some(q) = &mut self.score.events[i + 1].pitch {
                        *q = p;
                    }
                }
            }
            Accidental { alter } => {
                let alter = alter.clamp(-1, 1);
                let key = self.score.key;
                self.each_target(|e| {
                    if let Some(p) = &mut e.pitch {
                        // Repetir la misma alteración vuelve a la armadura.
                        p.alter = if p.alter == alter && alter != 0 { key_alter(key, p.d) } else { alter };
                    }
                });
            }
            Move { steps } => {
                let key = self.score.key;
                self.each_target(|e| {
                    if let Some(p) = &mut e.pitch {
                        p.d = (p.d + steps).clamp(7, 55);
                        p.alter = key_alter(key, p.d);
                    }
                });
            }
            Cursor { delta, extend } => {
                if n == 0 {
                    return;
                }
                let cur = self.head().map_or(n as i32, |h| h as i32);
                let next = (cur + delta).max(0) as usize;
                match self.sel {
                    Some((a, _)) if extend => self.sel = Some((a, next.min(n - 1))),
                    None if extend => self.sel = Some((n - 1, next.min(n - 1))),
                    _ if next >= n => self.sel = None,
                    _ => self.select_one(next),
                }
            }
            Select { index: Some(i), extend } if i < n => match self.sel {
                Some((a, _)) if extend => self.sel = Some((a, i)),
                _ => self.select_one(i),
            },
            Select { .. } => self.sel = None,
            SelectAll => self.sel = n.checked_sub(1).map(|l| (0, l)),
            RepeatStart => {
                if let Some((a, _)) = self.current_measure() {
                    self.snapshot();
                    self.score.events[a].repeat_start ^= true;
                }
            }
            RepeatEnd => {
                if let Some((_, b)) = self.current_measure() {
                    self.snapshot();
                    self.score.events[b - 1].repeat_end ^= true;
                }
            }
            Text { field, mut value } => {
                let target = match field.as_str() {
                    "title" | "composer" => None,
                    "chord" | "lyric" => match self.head() {
                        Some(h) => Some(h),
                        None => return,
                    },
                    _ => return,
                };
                truncate(&mut value, match field.as_str() { "chord" => 16, "lyric" => 32, _ => 120 });
                let id = (field, target);
                if self.typing.as_ref() != Some(&id) {
                    self.snapshot();
                }
                match (id.0.as_str(), target) {
                    ("title", _) => self.score.title = value,
                    ("composer", _) => self.score.composer = value,
                    ("chord", Some(h)) => self.score.events[h].chord = value,
                    ("lyric", Some(h)) => self.score.events[h].lyric = value,
                    _ => {}
                }
                self.typing = Some(id);
            }
            Meta { key, beats, beat_unit, tempo, clef } => {
                self.snapshot();
                if let Some(k) = key {
                    // Las notas que seguían la armadura anterior siguen la nueva.
                    let old = self.score.key;
                    for p in self.score.events.iter_mut().filter_map(|e| e.pitch.as_mut()) {
                        if p.alter == key_alter(old, p.d) {
                            p.alter = key_alter(k.clamp(-7, 7), p.d);
                        }
                    }
                    self.score.key = k;
                }
                self.score.beats = beats.unwrap_or(self.score.beats);
                self.score.beat_unit = beat_unit.unwrap_or(self.score.beat_unit);
                self.score.tempo = tempo.unwrap_or(self.score.tempo);
                self.score.clef = clef.unwrap_or(self.score.clef);
                self.score.sanitize();
            }
            Copy | Cut => {
                if let Some((a, b)) = self.range() {
                    self.clipboard = self.score.events[a..b].to_vec();
                    if matches!(cmd, Cut) {
                        self.remove_selected(false);
                    }
                }
            }
            Paste => {
                if self.clipboard.is_empty() || n + self.clipboard.len() > MAX_EVENTS {
                    return;
                }
                self.snapshot();
                let at = self.range().map_or(n, |r| r.1);
                let len = self.clipboard.len();
                self.score.events.splice(at..at, self.clipboard.clone());
                self.sel = Some((at, at + len - 1));
            }
            Undo => {
                if let Some((s, sel)) = self.undo.pop() {
                    self.redo.push((std::mem::replace(&mut self.score, s), self.sel));
                    self.sel = sel;
                }
            }
            Redo => {
                if let Some((s, sel)) = self.redo.pop() {
                    self.undo.push((std::mem::replace(&mut self.score, s), self.sel));
                    self.sel = sel;
                }
            }
            New => {
                self.snapshot();
                self.score = Score::default();
                self.sel = None;
            }
            Load { mut score, fresh } => {
                score.sanitize();
                self.snapshot();
                self.score = *score;
                self.sel = None;
                if fresh {
                    self.undo.clear();
                    self.redo.clear();
                }
            }
            Render => {}
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
