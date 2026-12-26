//! Núcleo de la app. La interfaz web le habla con mensajes JSON.

pub mod editor;
pub mod glyphs;
pub mod layout;
pub mod model;
pub mod play;

use editor::{Command, Editor};
use layout::Paper;
use model::Clef;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Edit {
        #[serde(flatten)]
        command: Command,
        #[serde(default)]
        paper: Paper,
    },
    Play { from: usize },
    Blank { paper: Paper, clef: Option<Clef>, staves: u8 },
    Glyphs,
}

pub fn respond(editor: &mut Editor, input: &str) -> Value {
    match serde_json::from_str::<Request>(input) {
        Err(e) => json!({ "error": e.to_string() }),
        Ok(Request::Edit { command, paper }) => {
            editor.apply(command);
            let layout = layout::layout(&editor.score, paper, editor.range());
            let head = editor.head().map(|h| &editor.score.events[h]);
            let measures = editor.score.measures();
            let at = editor.head().or_else(|| editor.score.events.len().checked_sub(1));
            let balance = at
                .and_then(|i| measures.iter().position(|m| m.start <= i && i < m.end))
                .map_or(0, |m| editor.score.measure_balance(&measures, m) as i8);
            json!({
                "layout": layout,
                "score": editor.score,
                "state": {
                    "head": editor.head(),
                    "range": editor.range(),
                    "dur": editor.dur,
                    "dot": editor.dot,
                    "triplet": editor.triplet,
                    "tie": at.is_some_and(|i| editor.score.events[i].tie),
                    "pitch": head.and_then(|e| e.pitch),
                    "chord": head.map(|e| e.chord.as_str()),
                    "lyric": head.map(|e| e.lyric.as_str()),
                    "balance": balance,
                    "canUndo": editor.can_undo(),
                    "canRedo": editor.can_redo(),
                }
            })
        }
        Ok(Request::Play { from }) => json!({ "tones": play::sequence(&editor.score, from) }),
        Ok(Request::Blank { paper, clef, staves }) => json!({ "layout": layout::blank(paper, clef, staves) }),
        Ok(Request::Glyphs) => {
            let defs: String = glyphs::GLYPHS
                .iter()
                .map(|(name, _, d)| format!(r#"<path id="g-{name}" d="{d}" fill="currentColor"/>"#))
                .collect();
            json!({ "defs": defs })
        }
    }
}

thread_local! {
    static EDITOR: RefCell<Editor> = RefCell::new(Editor::new());
}

/// Reserva `len` bytes para que JavaScript escriba el mensaje.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// Consume el mensaje escrito con `alloc` y devuelve `puntero << 32 | largo`.
///
/// # Safety
/// `ptr` y `len` deben venir de una llamada previa a `alloc`.
#[no_mangle]
pub unsafe extern "C" fn handle(ptr: *mut u8, len: usize) -> u64 {
    let input = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    let input = String::from_utf8_lossy(&input);
    let out = EDITOR.with(|e| respond(&mut e.borrow_mut(), &input).to_string());
    let out = out.into_bytes().into_boxed_slice();
    let len = out.len() as u64;
    (Box::into_raw(out) as *mut u8 as u64) << 32 | len
}

/// Libera una respuesta de `handle`.
///
/// # Safety
/// `ptr` y `len` deben venir de una respuesta de `handle`, una sola vez.
#[no_mangle]
pub unsafe extern "C" fn release(ptr: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}
