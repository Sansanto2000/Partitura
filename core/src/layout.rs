//! Maquetado a SVG. Unidad: un espacio de pentagrama (1,75 mm en papel).

use crate::glyphs::GLYPHS;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

pub const SPACE_MM: f32 = 1.75;
const MARGIN: f32 = 8.5;
/// Margen superior de las hojas con música (25 mm).
const TOP: f32 = 25.0 / SPACE_MM;
/// Cabezas de sistema: tamaño de letra de cifrado y letra.
const CHORD_SIZE: f32 = 2.2;
const LYRIC_SIZE: f32 = 2.0;

#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

impl Paper {
    pub fn size(self) -> (f32, f32) {
        let (w, h) = match self {
            Paper::A4 => (210.0, 297.0),
            Paper::Letter => (215.9, 279.4),
        };
        (w / SPACE_MM, h / SPACE_MM)
    }
}

/// Datos de un sistema para traducir clics en posiciones musicales.
#[derive(Serialize)]
pub struct System {
    pub page: usize,
    /// Línea superior del pentagrama.
    pub y: f32,
    pub top: f32,
    pub bottom: f32,
    pub first: usize,
    pub end: usize,
    /// Centro horizontal de cada evento, desde `first`.
    pub xs: Vec<f32>,
}

#[derive(Serialize)]
pub struct Layout {
    pub pages: Vec<String>,
    pub width: f32,
    pub height: f32,
    pub systems: Vec<System>,
}

fn glyph_width(name: &str) -> f32 {
    GLYPHS.iter().find(|g| g.0 == name).map_or(1.0, |g| g.1)
}

fn glyph(out: &mut String, name: &str, x: f32, y: f32) {
    let _ = write!(out, r##"<use href="#g-{name}" x="{x:.2}" y="{y:.2}"/>"##);
}

fn line(out: &mut String, x1: f32, y1: f32, x2: f32, y2: f32, w: f32) {
    let _ = write!(out, r#"<path d="M{x1:.2} {y1:.2}L{x2:.2} {y2:.2}" stroke="currentColor" stroke-width="{w}"/>"#);
}

fn rect(out: &mut String, class: &str, x: f32, y: f32, w: f32, h: f32) {
    let _ = write!(out, r#"<rect class="{class}" x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}"/>"#);
}

pub fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

fn text(out: &mut String, class: &str, x: f32, y: f32, size: f32, anchor: &str, s: &str) {
    let _ = write!(
        out,
        r#"<text class="{class}" x="{x:.2}" y="{y:.2}" font-size="{size}" text-anchor="{anchor}" fill="currentColor">{}</text>"#,
        escape(s)
    );
}

fn text_width(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * 0.55
}

fn page_open(w: f32, h: f32) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:.2} {h:.2}">"#)
}

fn staff_lines(out: &mut String, x0: f32, x1: f32, y: f32) {
    for i in 0..5 {
        line(out, x0, y + i as f32, x1, y + i as f32, 0.12);
    }
}

fn clef_glyph(out: &mut String, clef: Clef, x: f32, y: f32) {
    match clef {
        Clef::Treble => glyph(out, "gClef", x, y + 3.0),
        Clef::Bass => glyph(out, "fClef", x, y + 1.0),
    }
}

fn number(out: &mut String, n: u8, center: f32, y: f32) {
    let digits: Vec<String> = n.to_string().chars().map(|c| format!("timeSig{c}")).collect();
    let mut x = center - digits.iter().map(|d| glyph_width(d)).sum::<f32>() / 2.0;
    for d in digits {
        glyph(out, &d, x, y);
        x += glyph_width(&d);
    }
}

/// Posición vertical (relativa a la línea superior) de una altura.
fn y_of(clef: Clef, d: i32) -> f32 {
    (clef.top() - d) as f32 * 0.5
}

/// Evento medido dentro de su compás.
struct Item {
    i: usize,
    /// Espacio previo (alteración) y avance mínimo.
    before: f32,
    spring: f32,
    accidental: Option<i8>,
}

struct Bar {
    items: Vec<Item>,
    start: usize,
    repeat_start: bool,
    repeat_end: bool,
    warn: bool,
    width: f32,
}

fn measure_bars(score: &Score) -> Vec<Bar> {
    let measures = score.measures();
    let balance: Vec<bool> = (0..measures.len()).map(|i| score.measure_balance(&measures, i).is_ne()).collect();
    let mut tied_from: Option<Pitch> = None;
    measures
        .into_iter()
        .zip(balance)
        .map(|(m, warn)| {
            let mut alters: Vec<(i32, i8)> = Vec::new();
            let items: Vec<Item> = (m.start..m.end)
                .map(|i| {
                    let e = &score.events[i];
                    let accidental = e.pitch.and_then(|p| {
                        let current = alters.iter().rev().find(|a| a.0 == p.d).map_or_else(|| key_alter(score.key, p.d), |a| a.1);
                        alters.push((p.d, p.alter));
                        (p.alter != current && tied_from != Some(p)).then_some(p.alter)
                    });
                    tied_from = if e.tie { e.pitch } else { None };
                    let beats = (e.ticks() as f32 / 12.0).max(1.0);
                    let mut spring = 2.3 + 1.5 * beats.log2() + if e.dot { 0.7 } else { 0.0 };
                    spring = spring.max(text_width(&e.lyric, LYRIC_SIZE) + 0.6).max(text_width(&e.chord, CHORD_SIZE) + 0.6);
                    let before = if accidental.is_some() { 1.3 } else { 0.0 };
                    Item { i, before, spring, accidental }
                })
                .collect();
            let repeat_start = items.first().is_some_and(|it| score.events[it.i].repeat_start);
            let repeat_end = items.last().is_some_and(|it| score.events[it.i].repeat_end);
            let width = 1.2
                + items.iter().map(|it| it.before + it.spring).sum::<f32>()
                + if repeat_start { 1.8 } else { 0.0 }
                + if repeat_end { 1.2 } else { 0.0 };
            Bar { start: m.start, items, repeat_start, repeat_end, warn, width: width.max(9.0) }
        })
        .collect()
}

/// Nota ya ubicada en x.
struct Placed {
    i: usize,
    x: f32,
    accidental: Option<i8>,
}

/// Plica de una nota: dirección, x y extremo.
#[derive(Clone, Copy)]
struct Stem {
    up: bool,
    x: f32,
    tip: f32,
}

/// Grupos unidos por barra: corcheas y semicorcheas de un mismo tiempo.
fn beam_groups(score: &Score, bar: &Bar) -> Vec<Vec<usize>> {
    let beat = if score.beat_unit == 8 && score.beats.is_multiple_of(3) { WHOLE * 3 / 8 } else { WHOLE / 4 };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let (mut t, mut last_beat) = (0, u32::MAX);
    for (k, it) in bar.items.iter().enumerate() {
        let e = &score.events[it.i];
        if e.pitch.is_some() && e.dur >= 8 {
            let b = t / beat;
            match groups.last_mut() {
                Some(g) if b == last_beat && g.last() == Some(&(k.wrapping_sub(1))) => g.push(k),
                _ => groups.push(vec![k]),
            }
            last_beat = b;
        }
        t += e.ticks();
    }
    groups.retain(|g| g.len() > 1);
    groups
}

fn stems(score: &Score, placed: &[Placed], groups: &[Vec<usize>], y0: f32) -> Vec<Option<Stem>> {
    let clef = score.clef;
    let pos = |k: usize| score.events[placed[k].i].pitch.map(|p| y_of(clef, p.d));
    let stem_x = |k: usize, up: bool| placed[k].x + if up { glyph_width("noteheadBlack") - 0.06 } else { 0.06 };
    let mut out: Vec<Option<Stem>> = (0..placed.len())
        .map(|k| {
            let y = pos(k)?;
            if score.events[placed[k].i].dur == 1 {
                return None;
            }
            let up = y > 2.0;
            let tip = if up { (y - 3.5).min(2.0) } else { (y + 3.5).max(2.0) };
            Some(Stem { up, x: stem_x(k, up), tip: y0 + tip })
        })
        .collect();
    for g in groups {
        let ys: Vec<f32> = g.iter().map(|&k| pos(k).unwrap_or(2.0)).collect();
        let far = ys.iter().copied().fold(2.0f32, |a, y| if (y - 2.0).abs() > (a - 2.0).abs() { y } else { a });
        let up = far > 2.0;
        let dir = if up { -1.0 } else { 1.0 };
        let (first, last) = (stem_x(g[0], up), stem_x(*g.last().unwrap(), up));
        let slope = ((ys[ys.len() - 1] - ys[0]) * 0.5).clamp(-1.0, 1.0) / (last - first).max(0.1);
        // Desplaza la barra hasta que todas las plicas tengan largo suficiente.
        let base = g
            .iter()
            .zip(&ys)
            .map(|(&k, &y)| y + dir * 3.25 - slope * (stem_x(k, up) - first))
            .fold(if up { f32::MAX } else { f32::MIN }, |a, v| if up { a.min(v) } else { a.max(v) });
        for &k in g {
            let x = stem_x(k, up);
            out[k] = Some(Stem { up, x, tip: y0 + base + slope * (x - first) });
        }
    }
    out
}

fn beam(out: &mut String, a: (f32, f32), b: (f32, f32), thick: f32) {
    let _ = write!(
        out,
        r#"<path d="M{:.2} {:.2}L{:.2} {:.2}v{thick:.2}L{:.2} {:.2}Z" fill="currentColor"/>"#,
        a.0, a.1, b.0, b.1, a.0, a.1 + thick
    );
}

fn draw_beams(out: &mut String, score: &Score, placed: &[Placed], stems: &[Option<Stem>], g: &[usize]) {
    let pts: Vec<Stem> = g.iter().filter_map(|&k| stems[k]).collect();
    if pts.len() != g.len() {
        return;
    }
    let up = pts[0].up;
    let thick = if up { 0.5 } else { -0.5 };
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    beam(out, (first.x, first.tip), (last.x, last.tip), thick);
    let is16 = |n: usize| score.events[placed[g[n]].i].dur == 16;
    let slope = (last.tip - first.tip) / (last.x - first.x).max(0.1);
    let off = if up { 0.75 } else { -0.75 };
    let at = |x: f32| (x, first.tip + slope * (x - first.x) + off);
    for n in 0..g.len() {
        if !is16(n) {
            continue;
        }
        if n + 1 < g.len() && is16(n + 1) {
            beam(out, at(pts[n].x), at(pts[n + 1].x), thick);
        } else if n == 0 || !is16(n - 1) {
            let dx = if n + 1 < g.len() { 1.0 } else { -1.0 };
            let (a, b) = (at(pts[n].x), at(pts[n].x + dx));
            beam(out, a, b, thick);
        }
    }
}

fn tie(out: &mut String, x1: f32, x2: f32, y: f32, below: bool) {
    let h = if below { 1.1 } else { -1.1 };
    let dy = if below { 0.6 } else { -0.6 };
    let (y, mid) = (y + dy, (x2 - x1) * 0.25);
    let _ = write!(
        out,
        r#"<path d="M{x1:.2} {y:.2}C{:.2} {:.2} {:.2} {:.2} {x2:.2} {y:.2}C{:.2} {:.2} {:.2} {:.2} {x1:.2} {y:.2}Z" fill="currentColor" stroke="currentColor" stroke-width="0.08"/>"#,
        x1 + mid, y + h, x2 - mid, y + h,
        x2 - mid, y + h * 0.7, x1 + mid, y + h * 0.7
    );
}

/// Nota ubicada dentro de un sistema, para trazar ligaduras.
struct Anchor {
    i: usize,
    x: f32,
    y: f32,
    stem: Option<Stem>,
}

/// Arco de expresión, con la curvatura necesaria para no tocar las notas intermedias.
fn slur(out: &mut String, x1: f32, x2: f32, notes: &[&Anchor]) {
    // Va del lado de las cabezas si todas las plicas suben.
    let below = notes.iter().all(|n| n.stem.map_or(n.y > 0.0, |s| s.up));
    let dir = if below { 1.0 } else { -1.0 };
    // Punto más saliente de una nota hacia el lado del arco.
    let edge = |n: &Anchor| {
        let head = n.y + dir * 0.8;
        match n.stem {
            Some(s) if s.up != below => s.tip + dir * 0.4,
            _ => head,
        }
    };
    let (y1, y2) = (edge(notes[0]), edge(notes[notes.len() - 1]));
    let span = (x2 - x1).max(0.1);
    let mut bulge = (span * 0.08).clamp(1.1, 2.2);
    for n in notes {
        let f = (n.x + 0.6 - x1) / span;
        if f > 0.08 && f < 0.92 {
            let over = dir * (edge(n) - (y1 + (y2 - y1) * f));
            bulge = bulge.max((over + 0.3) / (3.0 * f * (1.0 - f)));
        }
    }
    let h = dir * bulge.min(12.0);
    let inner = h - dir * 0.3;
    let (a, b) = (x1 + span * 0.25, x2 - span * 0.25);
    let _ = write!(
        out,
        r#"<path class="slur" d="M{x1:.2} {y1:.2}C{a:.2} {:.2} {b:.2} {:.2} {x2:.2} {y2:.2}C{b:.2} {:.2} {a:.2} {:.2} {x1:.2} {y1:.2}Z" fill="currentColor" stroke="currentColor" stroke-width="0.08"/>"#,
        y1 + h, y2 + h, y2 + inner, y1 + inner
    );
}

/// Traza las ligaduras de un sistema. `left` y `right` son sus bordes para las que continúan.
fn draw_links(out: &mut String, score: &Score, anchors: &[Anchor], left: f32, right: f32) {
    let ev = &score.events;
    let Some(first) = anchors.first().map(|a| a.i) else { return };
    let end = anchors[anchors.len() - 1].i + 1;
    let linked = |i: usize| ev[i].tie && ev[i].pitch.is_some() && ev.get(i + 1).is_some_and(|n| n.pitch.is_some());
    let find = |i: usize| anchors.iter().find(|a| a.i == i);
    let below = |a: &Anchor| a.stem.map_or(a.y > 0.0, |s| s.up);

    // Prolongación: pares de igual altura (o la que queda esperando la próxima nota).
    for i in first.saturating_sub(1)..end {
        let pending = i + 1 == ev.len() && ev[i].tie;
        if !pending && !(linked(i) && ev[i].pitch == ev[i + 1].pitch) {
            continue;
        }
        match (find(i), find(i + 1)) {
            (Some(a), Some(b)) => tie(out, a.x + 1.2, b.x, a.y, below(a)),
            (Some(a), None) => tie(out, a.x + 1.2, if pending { a.x + 3.2 } else { right }, a.y, below(a)),
            (None, Some(b)) => tie(out, left.max(b.x - 2.5), b.x, b.y, below(b)),
            (None, None) => {}
        }
    }

    // Expresión: cadenas de notas ligadas que cambian de altura.
    let mut s = first;
    while s > 0 && linked(s - 1) {
        s -= 1;
    }
    while s < end {
        let mut t = s;
        while linked(t) {
            t += 1;
        }
        if (s..t).any(|i| ev[i].pitch != ev[i + 1].pitch) {
            let part: Vec<&Anchor> = anchors.iter().filter(|a| a.i >= s && a.i <= t).collect();
            if let (Some(a), Some(b)) = (part.first(), part.last()) {
                let x1 = if a.i == s { a.x + 0.6 } else { left };
                let x2 = if b.i == t { b.x + 0.6 } else { right };
                slur(out, x1, x2, &part);
            }
        }
        s = t + 1;
    }
}

fn draw_note(out: &mut String, score: &Score, p: &Placed, stem: Option<Stem>, beamed: bool, y0: f32) {
    let e = &score.events[p.i];
    let x = p.x;
    let Some(pitch) = e.pitch else {
        let (name, y) = match e.dur {
            1 => ("restWhole", 1.0),
            2 => ("restHalf", 2.0),
            4 => ("restQuarter", 2.0),
            8 => ("rest8th", 2.0),
            _ => ("rest16th", 2.0),
        };
        glyph(out, name, x, y0 + y);
        if e.dot {
            glyph(out, "augmentationDot", x + glyph_width(name) + 0.4, y0 + 1.5);
        }
        return;
    };
    let rel = y_of(score.clef, pitch.d);
    let y = y0 + rel;
    let head = match e.dur {
        1 => "noteheadWhole",
        2 => "noteheadHalf",
        _ => "noteheadBlack",
    };
    let w = glyph_width(head);
    // Líneas adicionales.
    let mut l = -1.0;
    while l >= rel {
        line(out, x - 0.4, y0 + l, x + w + 0.4, y0 + l, 0.16);
        l -= 1.0;
    }
    l = 5.0;
    while l <= rel {
        line(out, x - 0.4, y0 + l, x + w + 0.4, y0 + l, 0.16);
        l += 1.0;
    }
    if let Some(a) = p.accidental {
        let name = match a {
            1 | 2 => "accidentalSharp",
            0 => "accidentalNatural",
            _ => "accidentalFlat",
        };
        glyph(out, name, x - glyph_width(name) - 0.25, y);
    }
    glyph(out, head, x, y);
    if e.dot {
        let dy = if rel.fract() == 0.0 { -0.5 } else { 0.0 };
        glyph(out, "augmentationDot", x + w + 0.35, y + dy);
    }
    if let Some(s) = stem {
        line(out, s.x, y, s.x, s.tip, 0.12);
        if !beamed && e.dur >= 8 {
            let name = match (e.dur, s.up) {
                (8, true) => "flag8thUp",
                (8, false) => "flag8thDown",
                (_, true) => "flag16thUp",
                _ => "flag16thDown",
            };
            glyph(out, name, s.x - 0.06, s.tip);
        }
    }
}

fn draw_triplets(out: &mut String, score: &Score, placed: &[Placed], stems: &[Option<Stem>], y0: f32) {
    let mut k = 0;
    while k < placed.len() {
        let first = &score.events[placed[k].i];
        if !first.triplet {
            k += 1;
            continue;
        }
        // Un grupo se completa al sumar tres figuras como la primera.
        let goal = first.ticks() * 3;
        let (mut sum, mut end) = (0, k);
        while end < placed.len() && sum < goal && score.events[placed[end].i].triplet {
            sum += score.events[placed[end].i].ticks();
            end += 1;
        }
        let top = (k..end)
            .map(|n| {
                let note = score.events[placed[n].i].pitch.map_or(y0, |p| y0 + y_of(score.clef, p.d));
                stems[n].map_or(note, |s| s.tip.min(note))
            })
            .fold(y0, f32::min)
            - 1.2;
        let (a, b) = (placed[k].x, placed[end - 1].x + 1.2);
        let mid = (a + b) / 2.0;
        if b - a > 3.0 {
            line(out, a, top, mid - 1.0, top, 0.12);
            line(out, mid + 1.0, top, b, top, 0.12);
            line(out, a, top, a, top + 0.5, 0.12);
            line(out, b, top, b, top + 0.5, 0.12);
        }
        glyph(out, "tuplet3", mid - glyph_width("tuplet3") / 2.0, top + 0.7);
        k = end;
    }
}

fn repeat_sign(out: &mut String, x: f32, y: f32, start: bool) {
    let dir = if start { 1.0 } else { -1.0 };
    let thick = if start { x } else { x - 0.5 };
    rect(out, "ink", thick, y, 0.5, 4.0);
    line(out, x + dir * 0.9, y, x + dir * 0.9, y + 4.0, 0.16);
    let dot = if start { x + 1.3 } else { x - 1.7 };
    glyph(out, "repeatDot", dot, y + 1.5);
    glyph(out, "repeatDot", dot, y + 2.5);
}

fn header_width(score: &Score, first: bool) -> f32 {
    4.0 + score.key.unsigned_abs() as f32 * 1.05 + if first { 3.0 } else { 0.0 } + 0.8
}

/// Reparte los compases en sistemas según el ancho disponible.
fn break_lines(score: &Score, bars: &[Bar], avail: f32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let (mut start, mut used) = (0, header_width(score, true));
    for (i, b) in bars.iter().enumerate() {
        if i > start && used + b.width > avail {
            lines.push((start, i));
            start = i;
            used = header_width(score, false);
        }
        used += b.width;
    }
    lines.push((start, bars.len()));
    lines
}

pub fn layout(score: &Score, paper: Paper, sel: Option<(usize, usize)>) -> Layout {
    let (width, height) = paper.size();
    let avail = width - 2.0 * MARGIN;
    let bars = measure_bars(score);
    let lines = break_lines(score, &bars, avail);
    let mut pages = vec![page_open(width, height)];
    let mut systems = Vec::new();
    let mut y = TOP;

    if !score.title.is_empty() {
        text(&mut pages[0], "title", width / 2.0, y + 3.0, 4.2, "middle", &score.title);
        y += 5.5;
    }
    if !score.composer.is_empty() {
        text(&mut pages[0], "composer", width - MARGIN, y + 2.0, 2.2, "end", &score.composer);
        y += 3.0;
    }
    y += 1.0;

    let total = score.events.len();
    for (li, &(from, to)) in lines.iter().enumerate() {
        let group = &bars[from..to];
        let notes = group.iter().flat_map(|b| &b.items).filter_map(|it| score.events[it.i].pitch);
        let (mut hi, mut lo) = (0.0f32, 4.0f32);
        for p in notes {
            let r = y_of(score.clef, p.d);
            hi = hi.min(r - if r > 2.0 { 3.6 } else { 0.8 });
            lo = lo.max(r + if r > 2.0 { 0.8 } else { 3.6 });
        }
        let has = |f: fn(&Event) -> bool| group.iter().flat_map(|b| &b.items).any(|it| f(&score.events[it.i]));
        if has(|e| e.tie) {
            (hi, lo) = (hi - 1.5, lo + 1.5);
        }
        let chord_y = (hi - 0.8).min(-1.6);
        let tempo_room = if li == 0 { 2.8 } else { 0.0 };
        let head = -chord_y + if has(|e| !e.chord.is_empty()) { CHORD_SIZE } else { 0.0 } + tempo_room;
        let lyric_y = (lo + 2.2).max(7.0);
        let foot = if has(|e| !e.lyric.is_empty()) { lyric_y + 1.0 } else { lo.max(5.0) };
        let tall = head + foot + 2.5;
        if y + tall > height - MARGIN && y > TOP + 0.1 {
            pages.push(page_open(width, height));
            y = TOP;
        }
        let page = pages.len() - 1;
        let y0 = y + head;
        let mut out = String::new();
        let mut ink = String::new();

        let natural: f32 = header_width(score, li == 0) + group.iter().map(|b| b.width).sum::<f32>();
        let springs: f32 = group.iter().flat_map(|b| &b.items).map(|it| it.spring).sum();
        let last_line = li + 1 == lines.len();
        // El último sistema no se estira si quedó muy corto.
        let extra = if last_line && natural < avail * 0.7 { 0.0 } else { avail - natural };
        let right = MARGIN + natural + extra;
        let stretch = if springs > 0.0 { extra / springs } else { 0.0 };

        staff_lines(&mut ink, MARGIN, right, y0);
        clef_glyph(&mut ink, score.clef, MARGIN + 0.6, y0);
        let mut x = MARGIN + 4.0;
        let treble: [i32; 7] = if score.key > 0 { [38, 35, 39, 36, 33, 37, 34] } else { [34, 37, 33, 36, 32, 35, 31] };
        for &d in treble.iter().take(score.key.unsigned_abs() as usize) {
            let d = if score.clef == Clef::Bass { d - 14 } else { d };
            let name = if score.key > 0 { "accidentalSharp" } else { "accidentalFlat" };
            glyph(&mut ink, name, x, y0 + y_of(score.clef, d));
            x += 1.05;
        }
        if li == 0 {
            number(&mut ink, score.beats, x + 1.5, y0 + 1.0);
            number(&mut ink, score.beat_unit, x + 1.5, y0 + 3.0);
            let ty = y0 - head + 2.0;
            glyph(&mut ink, "metNoteQuarterUp", MARGIN, ty);
            text(&mut ink, "tempo", MARGIN + 1.8, ty, 2.0, "start", &format!("= {}", score.tempo));
        }
        x = MARGIN + header_width(score, li == 0);
        let left = x;
        let mut anchors: Vec<Anchor> = Vec::new();

        let mut sys = System { page, y: y0, top: y, bottom: y + tall, first: group[0].start, end: group[0].start, xs: Vec::new() };
        for (bi, bar) in group.iter().enumerate() {
            let bar_x = x;
            let bar_w = bar.width + bar.items.iter().map(|it| it.spring * stretch).sum::<f32>()
                // Un compás vacío absorbe el estiramiento que no tiene dónde ir.
                + if springs == 0.0 { extra / group.len() as f32 } else { 0.0 };
            if bar.warn {
                rect(&mut out, "warn", bar_x, y0 - 0.5, bar_w, 5.0);
            }
            if bar.repeat_start {
                repeat_sign(&mut ink, bar_x, y0, true);
                x += 1.8;
            }
            x += 1.2;
            let placed: Vec<Placed> = bar
                .items
                .iter()
                .map(|it| {
                    let w = it.spring * (1.0 + stretch);
                    let nx = x + it.before;
                    x = nx + w;
                    Placed { i: it.i, x: nx, accidental: it.accidental }
                })
                .collect();
            let groups = beam_groups(score, bar);
            let stems = stems(score, &placed, &groups, y0);
            for (k, p) in placed.iter().enumerate() {
                if sel.is_some_and(|(a, b)| p.i >= a && p.i < b) {
                    rect(&mut out, "sel", p.x - 0.6, y0 + hi.min(-0.5), 2.4, lo.max(4.5) - hi.min(-0.5));
                }
                let e = &score.events[p.i];
                let _ = write!(ink, r#"<g class="ev" data-i="{}">"#, p.i);
                draw_note(&mut ink, score, p, stems[k], groups.iter().any(|g| g.contains(&k)), y0);
                if !e.chord.is_empty() {
                    text(&mut ink, "chord", p.x, y0 + chord_y, CHORD_SIZE, "start", &e.chord);
                }
                if !e.lyric.is_empty() {
                    text(&mut ink, "lyric", p.x + 0.6, y0 + lyric_y, LYRIC_SIZE, "middle", &e.lyric);
                }
                ink.push_str("</g>");
                sys.xs.push(p.x + 0.6);
                sys.end = p.i + 1;

                if let Some(q) = e.pitch {
                    anchors.push(Anchor { i: p.i, x: p.x, y: y0 + y_of(score.clef, q.d), stem: stems[k] });
                }
            }
            for g in &groups {
                draw_beams(&mut ink, score, &placed, &stems, g);
            }
            draw_triplets(&mut ink, score, &placed, &stems, y0);

            x = bar_x + bar_w;
            let is_final = last_line && bi + 1 == group.len();
            if bar.repeat_end {
                repeat_sign(&mut ink, x, y0, false);
            } else if is_final && total > 0 {
                line(&mut ink, x - 0.9, y0, x - 0.9, y0 + 4.0, 0.16);
                rect(&mut ink, "ink", x - 0.5, y0, 0.5, 4.0);
            } else {
                line(&mut ink, x, y0, x, y0 + 4.0, 0.16);
            }
        }
        draw_links(&mut ink, score, &anchors, left, right);
        pages[page].push_str(&out);
        pages[page].push_str(&ink);
        systems.push(sys);
        y += tall;
    }
    for p in &mut pages {
        p.push_str("</svg>");
    }
    Layout { pages, width, height, systems }
}

/// Hoja pentagramada vacía.
pub fn blank(paper: Paper, clef: Option<Clef>, staves: u8) -> Layout {
    let (width, height) = paper.size();
    let n = staves.clamp(6, 14);
    let gap = (height - 2.0 * MARGIN - 4.0) / (n - 1) as f32;
    let mut page = page_open(width, height);
    for i in 0..n {
        let y = MARGIN + i as f32 * gap;
        staff_lines(&mut page, MARGIN, width - MARGIN, y);
        if let Some(c) = clef {
            clef_glyph(&mut page, c, MARGIN + 0.6, y);
        }
    }
    page.push_str("</svg>");
    Layout { pages: vec![page], width, height, systems: Vec::new() }
}
