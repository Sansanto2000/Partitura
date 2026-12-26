use partituras_core::editor::{Command as C, Editor};
use partituras_core::layout::{blank, layout, Paper};
use partituras_core::model::*;
use partituras_core::{play, respond};

fn typed(steps: &[i32]) -> Editor {
    let mut ed = Editor::new();
    for &step in steps {
        ed.apply(C::Note { step });
    }
    ed
}

#[test]
fn elige_la_octava_mas_cercana() {
    let ed = typed(&[0, 6, 0, 4]); // do si do sol
    let d: Vec<i32> = ed.score.events.iter().map(|e| e.pitch.unwrap().d).collect();
    assert_eq!(d, vec![35, 34, 35, 32]);
}

#[test]
fn compases_automaticos() {
    let mut ed = typed(&[0; 9]);
    assert_eq!(ed.score.measures().len(), 3);
    ed.apply(C::Meta { key: None, beats: Some(3), beat_unit: None, tempo: None, clef: None });
    assert_eq!(ed.score.measures().len(), 3);
}

#[test]
fn duraciones() {
    let mut e = typed(&[0]).score.events[0].clone();
    assert_eq!(e.ticks(), 48);
    e.dot = true;
    assert_eq!(e.ticks(), 72);
    (e.dot, e.triplet, e.dur) = (false, true, 8);
    assert_eq!(e.ticks() * 3, 48);
}

#[test]
fn armadura_y_alteraciones() {
    let mut ed = Editor::new();
    ed.apply(C::Meta { key: Some(1), beats: None, beat_unit: None, tempo: None, clef: None });
    ed.apply(C::Note { step: 3 }); // fa
    assert_eq!(ed.score.events[0].pitch.unwrap().alter, 1);
    ed.apply(C::Accidental { alter: 0 });
    ed.apply(C::Note { step: 3 }); // hereda el becuadro dentro del compás
    assert_eq!(ed.score.events[1].pitch.unwrap().alter, 0);
    ed.apply(C::Note { step: 3 });
    ed.apply(C::Note { step: 3 });
    ed.apply(C::Note { step: 3 }); // compás nuevo: vuelve la armadura
    assert_eq!(ed.score.events[4].pitch.unwrap().alter, 1);
    assert_eq!(Pitch { d: 28, alter: 0 }.midi(), 60);
}

#[test]
fn deshacer_y_rehacer() {
    let mut ed = typed(&[0, 1, 2]);
    ed.apply(C::Undo);
    assert_eq!(ed.score.events.len(), 2);
    ed.apply(C::Redo);
    assert_eq!(ed.score.events.len(), 3);
    // Escribir un título es un solo paso.
    for v in ["a", "ab", "abc"] {
        ed.apply(C::Text { field: "title".into(), value: v.into() });
    }
    ed.apply(C::Undo);
    assert_eq!(ed.score.title, "");
}

#[test]
fn copiar_pegar_y_borrar() {
    let mut ed = typed(&[0, 1]);
    ed.apply(C::SelectAll);
    ed.apply(C::Copy);
    ed.apply(C::Paste);
    assert_eq!(ed.score.events.len(), 4);
    ed.apply(C::SelectAll);
    ed.apply(C::Delete);
    assert!(ed.score.events.is_empty() && ed.sel.is_none());
    ed.apply(C::Backspace);
}

#[test]
fn reproduce_repeticiones_y_ligaduras() {
    let mut ed = typed(&[0, 1]);
    ed.apply(C::RepeatEnd);
    let tones = play::sequence(&ed.score, 0);
    assert_eq!(tones.iter().map(|t| t.i).collect::<Vec<_>>(), vec![0, 1, 0, 1]);
    let mut ed = typed(&[0]);
    ed.apply(C::Tie);
    ed.apply(C::Note { step: 0 });
    let tones = play::sequence(&ed.score, 0);
    assert_eq!(tones.len(), 1);
    assert!((tones[0].len - 2.0 * 60.0 / 90.0).abs() < 1e-9);
}

#[test]
fn guarda_y_abre() {
    let ed = typed(&[0, 1, 2]);
    let json = serde_json::to_string(&ed.score).unwrap();
    let mut other = Editor::new();
    let out = respond(&mut other, &format!(r#"{{"op":"edit","cmd":"load","score":{json}}}"#));
    assert!(out.get("error").is_none(), "{out}");
    assert_eq!(other.score, ed.score);
}

#[test]
fn archivo_hostil() {
    let mut ed = Editor::new();
    let out = respond(&mut ed, r#"{"op":"edit","cmd":"load","score":{"title":"<script>","key":99,"beats":0,"events":[{"dur":0,"pitch":{"d":9999}}]}}"#);
    assert!(!out["layout"]["pages"][0].as_str().unwrap().contains("<script>"));
    assert_eq!((ed.score.key, ed.score.beats, ed.score.events[0].dur), (7, 1, 4));
}

#[test]
fn pagina_partituras_largas() {
    let ed = typed(&[0, 1, 2, 3].repeat(200));
    let l = layout(&ed.score, Paper::A4, None);
    assert!(l.pages.len() > 1);
    assert_eq!(l.systems.iter().map(|s| s.xs.len()).sum::<usize>(), 800);
    for s in &l.systems {
        assert!(s.bottom <= l.height && s.xs.iter().all(|&x| x < l.width));
    }
    assert_eq!(blank(Paper::Letter, None, 12).pages.len(), 1);
}

#[test]
fn la_figura_elegida_es_para_la_proxima_nota() {
    let mut ed = typed(&[0]);
    ed.apply(C::Duration { dur: 8 });
    ed.apply(C::Note { step: 1 });
    assert_eq!(ed.score.events.iter().map(|e| e.dur).collect::<Vec<_>>(), vec![4, 8]);
    // Flechas y alteraciones corrigen la última nota escrita.
    ed.apply(C::Move { steps: 1 });
    ed.apply(C::Accidental { alter: 1 });
    let p = ed.score.events[1].pitch.unwrap();
    assert_eq!((p.d, p.alter, ed.sel), (37, 1, None));
    // Con una nota seleccionada, la figura la cambia.
    ed.apply(C::Select { index: Some(0), extend: false });
    ed.apply(C::Duration { dur: 2 });
    assert_eq!(ed.score.events[0].dur, 2);
}

#[test]
fn ninguna_secuencia_de_comandos_rompe_el_nucleo() {
    let mut seed = 7u64;
    let mut rand = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 33) % n
    };
    let cmds = [
        r#""note","step":$"#, r#""place","d":3$,"at":$"#, r#""rest""#, r#""delete""#, r#""backspace""#,
        r#""duration","dur":$"#, r#""dot""#, r#""triplet""#, r#""tie""#, r#""accidental","alter":1"#,
        r#""move","steps":-3"#, r#""move","steps":$"#, r#""cursor","delta":-2,"extend":true"#, r#""cursor","delta":$,"extend":false"#,
        r#""select","index":$,"extend":true"#, r#""select","index":null"#, r#""select_all""#,
        r#""repeat_start""#, r#""repeat_end""#, r#""text","field":"lyric","value":"la<&>""#,
        r#""meta","key":$,"beats":$"#, r#""meta","clef":"bass""#, r#""copy""#, r#""cut""#, r#""paste""#,
        r#""undo""#, r#""redo""#,
    ];
    for _ in 0..30 {
        let mut ed = Editor::new();
        for _ in 0..300 {
            let cmd = cmds[rand(cmds.len() as u64) as usize].replace('$', &rand(9).to_string());
            let out = respond(&mut ed, &format!(r#"{{"op":"edit","cmd":{cmd}}}"#));
            assert!(out.get("error").is_none(), "{cmd}: {out}");
            let n = ed.score.events.len();
            assert!(ed.range().is_none_or(|(a, b)| a < b && b <= n), "selección {:?} de {n}", ed.sel);
            let svg = out["layout"]["pages"].to_string();
            assert!(!svg.contains("NaN") && !svg.contains("inf\"") && !svg.contains("la<&"), "{cmd}");
        }
        play::sequence(&ed.score, 0);
    }
}

#[test]
fn ligar_nunca_cambia_alturas() {
    let pitches = |ed: &Editor| ed.score.events.iter().map(|e| e.pitch.unwrap().d).collect::<Vec<_>>();
    // Cursor al final: queda ligada a la próxima, sin agregar nada.
    let mut ed = typed(&[0]);
    ed.apply(C::Tie);
    assert_eq!(ed.score.events.len(), 1);
    ed.apply(C::Note { step: 1 });
    assert_eq!(pitches(&ed), vec![35, 36]);
    let tones = play::sequence(&ed.score, 0);
    assert_eq!(tones.iter().map(|t| t.legato).collect::<Vec<_>>(), vec![false, true]);
    let svg = |ed: &Editor| layout(&ed.score, Paper::A4, None).pages.concat();
    assert_eq!(svg(&ed).matches(r#"class="slur""#).count(), 1);

    // Varias seleccionadas: un solo arco, y repetir lo quita.
    let mut ed = typed(&[0, 2, 1, 4]);
    let before = pitches(&ed);
    ed.apply(C::SelectAll);
    ed.apply(C::Tie);
    assert_eq!(ed.score.events.iter().map(|e| e.tie).collect::<Vec<_>>(), vec![true, true, true, false]);
    assert_eq!(svg(&ed).matches(r#"class="slur""#).count(), 1);
    assert_eq!(pitches(&ed), before);
    ed.apply(C::Tie);
    assert!(ed.score.events.iter().all(|e| !e.tie));

    // Una seleccionada se une con la siguiente; si suenan igual no hay arco de expresión.
    let mut ed = typed(&[0, 0]);
    ed.apply(C::Select { index: Some(0), extend: false });
    ed.apply(C::Tie);
    assert_eq!(play::sequence(&ed.score, 0).len(), 1);
    assert_eq!(svg(&ed).matches(r#"class="slur""#).count(), 0);
}

#[test]
fn la_ligadura_continua_en_el_renglon_siguiente() {
    let mut ed = typed(&[0, 1, 2, 3].repeat(20));
    ed.apply(C::SelectAll);
    ed.apply(C::Tie);
    let l = layout(&ed.score, Paper::A4, None);
    assert!(l.systems.len() > 1);
    assert_eq!(l.pages.concat().matches(r#"class="slur""#).count(), l.systems.len());
}
