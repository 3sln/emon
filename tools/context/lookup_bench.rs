// Time the generated implementation including Unicode normalization, with a reused index.
use emon::emon::lexicon::*;
use emon::port::{cells_at, cells_drop, cells_len, cells_push, Cells};
use std::collections::BTreeMap;
use std::time::Instant;

fn load(s: &str, buf: &mut Cells) {
    cells_drop(buf, 0);
    for c in s.chars() {
        cells_push(buf, c as i32);
    }
}

// Independent full dynamic programming. The warm-up verifies every sense and
// distance before the timed passes, including duplicate keys and exact precedence.
fn verify(keys: &Cells, q: &Cells, hits: &Cells, input: &str) {
    let size = cells_len(q);
    let radius = if size < 4 {
        0
    } else if size < 8 {
        1
    } else {
        2
    };
    let mut expected = Vec::new();
    let mut key = 0;
    while key < cells_len(keys) && size <= 64 {
        let n = cells_at(keys, key);
        if (size - n).abs() <= radius {
            let mut costs = [0; 65];
            for j in 0..=n {
                costs[j as usize] = j;
            }
            for i in 0..size {
                let mut diagonal = i;
                costs[0] = i + 1;
                for j in 0..n {
                    let c = j as usize;
                    let old = costs[c + 1];
                    let change = (cells_at(q, i) != cells_at(keys, key + 5 + j)) as i32;
                    costs[c + 1] = (diagonal + change).min(1 + old.min(costs[c]));
                    diagonal = old;
                }
            }
            let d = costs[n as usize];
            if d <= radius {
                expected.push((key, d));
            }
        }
        key += 5 + n;
    }
    if expected.iter().any(|x| x.1 == 0) {
        expected.retain(|x| x.1 == 0);
    }
    let mut actual: Vec<_> = (0..cells_len(hits))
        .step_by(2)
        .map(|i| (cells_at(hits, i), cells_at(hits, i + 1)))
        .collect();
    actual.sort();
    assert_eq!(actual, expected, "{input:?}");
}

fn main() {
    let spans = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let mut docs = BTreeMap::new();
    for row in spans.lines() {
        let parts: Vec<_> = row.split('\t').collect();
        docs.entry(parts[0]).or_insert_with(Vec::new).push(parts[3]);
    }
    for (name, pack) in [
        ("fi receipts", emon::lexicons::fi::RECEIPTS),
        ("everything", emon::lexicons::EVERYTHING),
    ] {
        let data = pack.concat();
        let (mut keys, mut idx, mut work) = (Cells::new(), Cells::new(), Cells::new());
        let (mut raw, mut q, mut hits) = (Cells::new(), Cells::new(), Cells::new());
        let start = Instant::now();
        load(&data, &mut raw);
        let n = lx_build(&mut raw, &mut keys, &mut idx, &mut work);
        assert!(n > 0);
        let build = start.elapsed();
        let mut times = Vec::new();
        let mut matches = 0;
        for trial in 0..31 {
            for doc in docs.values() {
                let start = Instant::now();
                for s in doc {
                    load(s, &mut raw);
                    let len = cells_len(&raw);
                    cells_drop(&mut q, 0);
                    lx_clean(&mut raw, 0, len, &mut q, &mut work);
                    let count = lx_find(&mut keys, &mut idx, &mut q, &mut hits, &mut work);
                    assert!(count >= 0);
                    if trial == 0 {
                        verify(&keys, &q, &hits, s);
                    }
                    matches += count;
                }
                if trial > 0 {
                    times.push(start.elapsed());
                }
            }
        }
        times.sort();
        println!("{name}: {n} senses, {} bytes, {} index+key bytes, build {build:?}, {} docs, p50 {:?}, p95 {:?}, {} matches per pass",
                 data.len(), 4*(cells_len(&keys)+cells_len(&idx)), docs.len(),
                 times[times.len()/2], times[times.len()*95/100], matches/31);
    }

    let engine = emon::Engine::new(emon::Config::default());
    let bytes = std::fs::read("test/corpus/synth/pdf/bank-statement.pdf").unwrap();
    let reading = engine
        .recognize(emon::Input::bytes(bytes), &emon::Options::default())
        .unwrap();
    let words = reading.word_count();
    assert_eq!(reading.word_text(0).as_deref(), Some("Account"));
    let mut layout = reading.reconstruct().unwrap();
    let mut dictionary =
        emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let mut times = Vec::new();
    for trial in 0..101 {
        let start = Instant::now();
        let result = layout.interpret(&mut dictionary);
        let elapsed = start.elapsed();
        assert!(result
            .rows()
            .any(|row| row.field_key == "account_number" && row.sensitivity == "sensitive"));
        let rows = result
            .rows()
            .filter(|row| matches!(row.role.as_str(), "balance" | "debit" | "credit"))
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 221);
        assert_eq!(rows[1].role, "debit");
        assert_eq!(
            layout.word_text(rows[1].value_words.start).as_deref(),
            Some("79.81")
        );
        if trial > 0 {
            times.push(elapsed);
        }
    }
    times.sort();
    println!(
        "Bank statement, {words} words, interpretation and annotations p50 {:?}, p95 {:?}",
        times[50], times[95]
    );
}
