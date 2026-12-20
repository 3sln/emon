// Offline adapter for the generated Kin reconciliation experiment.
use emon::port;
use emon::port::{cells_at, cells_len, cells_push, Cells};
use generated::*;
#[allow(unused_assignments, unused_mut)]
mod generated {
    include!("../../gen/rust/emon/continuity.rs");
}

fn main() {
    use std::io::{self, BufRead};
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut numbers = line.split_whitespace().map(|v| v.parse::<i32>().unwrap());
        let subtotal = numbers.next().unwrap();
        let mut read = || {
            let mut v = Cells::new();
            for _ in 0..numbers.next().unwrap() {
                cells_push(&mut v, numbers.next().unwrap());
            }
            v
        };
        let (mut joined, mut photos, mut maps) = (read(), read(), read());
        let (mut links, mut picks) = (Cells::new(), Cells::new());
        let ok = ct_reconcile(
            &mut joined,
            &mut photos,
            &mut maps,
            subtotal,
            -1,
            -1,
            &mut links,
            &mut picks,
        );
        if ok == 1 && numbers.clone().next().is_some() {
            let mut terms = Cells::new();
            for _ in 0..numbers.next().unwrap() {
                cells_push(&mut terms, numbers.next().unwrap());
            }
            ct_lexical(&mut joined, &mut photos, &mut terms, &mut links, &mut picks);
            if numbers.clone().next().is_some() {
                let mut boxes = Cells::new();
                for _ in 0..numbers.next().unwrap() {
                    cells_push(&mut boxes, numbers.next().unwrap());
                }
                ct_price_links(
                    &mut joined,
                    &mut photos,
                    &mut maps,
                    &mut boxes,
                    &mut links,
                    &mut picks,
                );
            }
        }
        print!("{ok}");
        for result in [&links, &picks] {
            for i in 0..cells_len(result) {
                print!(" {}", cells_at(result, i));
            }
        }
        println!();
    }
}
