// Replay normalized observations through the generated passes, without a document prior.
use emon::emon::{
    evidence::*, lexicon::*, model::model_init, physical::rd_layout, semantic::si_interpret,
};
use emon::port::{cells_drop, cells_len, cells_push, Cells};
use std::io::{self, BufRead};
fn scalars(s: &str) -> Cells {
    let mut c = Cells::new();
    for ch in s.chars() {
        cells_push(&mut c, ch as i32);
    }
    c
}
fn main() {
    let mut pack = String::new();
    for arg in std::env::args().skip(1) {
        pack.push_str(&std::fs::read_to_string(arg).unwrap());
    }
    let empty = Cells::new;
    let (mut keys, mut index) = (empty(), empty());
    assert!(lx_build(&mut scalars(&pack), &mut keys, &mut index, &mut empty()) >= 0);
    let (mut nodes, mut attrs) = (empty(), empty());
    model_init(
        &mut nodes,
        &mut attrs,
        &mut empty(),
        &mut empty(),
        &mut empty(),
        &mut empty(),
        &mut empty(),
    );
    let mut lines = io::stdin().lock().lines();
    while let Some(n) = lines.next() {
        let mut words = empty();
        let mut text = empty();
        // Optional original count and row height mark an appended reread run.
        let header = n.unwrap();
        let mut parts = header.split_whitespace().map(|v| v.parse::<i32>().unwrap());
        let count = parts.next().unwrap();
        let original = parts.next();
        for _ in 0..count {
            let line = lines.next().unwrap().unwrap();
            let mut fields = line.split_whitespace().map(|i| i.parse::<i32>().unwrap());
            let mut word = [0; 19];
            for f in [
                hd_page(),
                hd_line(),
                hd_x0(),
                hd_y0(),
                hd_x1(),
                hd_y1(),
                hd_conf(),
                16,
                17,
            ] {
                word[f as usize] = fields.next().unwrap();
            }
            if word[17] != 0 {
                word[17] = op_seal_strip();
            }
            let start = cells_len(&text);
            for cp in fields {
                cells_push(&mut text, cp);
            }
            word[hd_tstart() as usize] = start;
            word[hd_tlen() as usize] = cells_len(&text) - start;
            for val in word {
                cells_push(&mut words, val);
            }
        }
        if let Some(n) = original {
            let height = parts.next().unwrap();
            assert!((0..=count).contains(&n) && parts.next().is_none());
            let mut projected = empty();
            let splits = emon::emon::physical::rd_project_prices(
                &mut words, &mut text, n, height, &mut empty(), &mut projected, &mut empty(),
            );
            if splits > 0 {
                words = projected;
            } else {
                cells_drop(&mut words, n * 19);
            }
        }
        let mut links = empty();
        rd_layout(&mut words, &mut text, &mut links);
        let mut out = String::new();
        si_interpret(
            &mut out,
            &mut words,
            &mut text,
            &mut links,
            &mut keys,
            &mut index,
            &mut empty(),
            &mut empty(),
            &mut nodes,
            &mut attrs,
            &mut empty(),
            &mut empty(),
            &mut empty(),
            &mut empty(),
            &mut empty(),
            &mut empty(),
            &mut empty(),
            &mut empty(),
            &mut empty(),
        );
        println!("{out}");
    }
}
