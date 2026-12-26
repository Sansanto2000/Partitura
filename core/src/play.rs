//! Secuencia de reproducción: despliega repeticiones y une ligaduras.

use crate::model::Score;
use serde::Serialize;

#[derive(Serialize, PartialEq, Debug)]
pub struct Tone {
    /// `None` es un silencio.
    pub midi: Option<i32>,
    /// Segundos desde el comienzo.
    pub start: f64,
    pub len: f64,
    /// Se canta de corrido desde la nota anterior.
    pub legato: bool,
    /// Índice del evento, para resaltarlo.
    pub i: usize,
}

pub fn sequence(score: &Score, from: usize) -> Vec<Tone> {
    let ev = &score.events;
    let mut order = Vec::new();
    let (mut back, mut i) = (0, 0);
    let mut done = vec![false; ev.len()];
    while i < ev.len() {
        if ev[i].repeat_start {
            back = i;
        }
        order.push(i);
        if ev[i].repeat_end {
            if !done[i] {
                done[i] = true;
                i = back;
                continue;
            }
            back = i + 1;
        }
        i += 1;
    }
    let first = order.iter().position(|&i| i >= from).unwrap_or(order.len());
    // Negra = tempo.
    let tick = 60.0 / score.tempo as f64 / 48.0;
    let mut out: Vec<Tone> = Vec::new();
    let mut t = 0.0;
    let mut tied = false;
    for &i in &order[first..] {
        let e = &ev[i];
        let len = e.ticks() as f64 * tick;
        let midi = e.pitch.map(|p| p.midi());
        match out.last_mut() {
            Some(last) if tied && midi.is_some() && last.midi == midi => last.len += len,
            last => {
                let legato = tied && midi.is_some() && last.is_some_and(|l| l.midi.is_some());
                out.push(Tone { midi, start: t, len, legato, i });
            }
        }
        tied = e.tie;
        t += len;
    }
    out
}
