// Offline only. Reconstruct the same document with the independently checked
// candidates from tools/context/joint_rows.mjs. Never schedule this in the SDK.
#[test]
#[ignore = "requires local Apple Vision and a private joint-row replay"]
fn joint_document_probe() {
    use crate::emon::{
        evidence::*,
        physical::{rd_layout, rd_scope},
    };
    use std::fmt::Write;
    let read = |key| std::fs::read_to_string(std::env::var(key).unwrap()).unwrap();
    let config = Config {
        ocr: Some(OcrPort(std::sync::Arc::new(
            crate::vision::VisionOcr::new().unwrap(),
        ))),
        ..Config::default()
    };
    let engine = Engine::new(config);
    let opts = Options {
        ocr_engine: OcrEngine::AppleVision,
        ..Options::default()
    };
    let pack = read("JOINT_LEXICON");
    let mut dict = Dictionary::from_shards([pack]).unwrap();
    let directory = std::path::PathBuf::from(std::env::var_os("JOINT_DIR").unwrap());
    let manifest = std::fs::read_to_string(directory.join("cases")).unwrap();
    assert!(!manifest.is_empty());
    let mut cases = manifest.lines();
    while let Some(image) = cases.next() {
        let mut reading = engine
            .recognize(crate::Input::bytes(std::fs::read(image).unwrap()), &opts)
            .unwrap();
        let n = reading.word_count();
        assert!((1..=4096).contains(&n));
        let run = or_count(&mut reading.unit.ev.oruns);
        let expected = cases.next().unwrap();
        assert!(
            reading.to_json().trim() == std::fs::read_to_string(expected).unwrap().trim(),
            "stale crop inputs"
        );
        let sub: i32 = cases.next().unwrap().parse().unwrap();
        assert!((0..n).contains(&sub));
        let doc = &mut reading.unit.doc;
        let w = &mut reading.words;
        let mut boxes = Cells::new();
        let mut replacements = Vec::new();
        let mut evidence = String::new();
        // Supply one original label and seven crops in geometric row order.
        // Keep raw tax markers in evidence and shorten only the projected text span.
        for j in 0..8 {
            let id = if j == 4 {
                sub
            } else {
                let mut parts = cases.next().unwrap().splitn(5, ' ');
                let mut head = [0; 19];
                for value in &mut head[1..5] {
                    *value = parts.next().unwrap().parse().unwrap();
                }
                head[0] = 1;
                head[16] = run;
                head[11] = cells_len(&doc.et);
                for c in parts.next().unwrap().chars() {
                    cells_push(&mut doc.et, c as i32);
                }
                head[12] = cells_len(&doc.et) - head[11];
                head[13] = j;
                let id = cells_len(w) / 19;
                for v in head {
                    cells_push(w, v);
                }
                id
            };
            let get = |k| cells_at(w, id * 19 + k);
            let rect = [1, 2, 3, 4].map(get);
            for x in rect {
                cells_push(&mut boxes, x);
            }
            let mut len = get(12);
            if matches!(j, 1 | 3)
                && char::from_u32(cells_at(&doc.et, get(11) + len - 1) as u32)
                    .unwrap()
                    .is_ascii_alphabetic()
            {
                len -= 1;
            }
            replacements.push((id, rect, get(11), len));
        }
        let top = replacements[0].1[1];
        // Only remove display words covered by the new cells. Never remove
        // text just because it lies between the columns in the same band.
        let mut wd = Cells::new();
        let mut ln = Cells::new();
        let mut inserted = false;
        for i in 0..ln_count(&mut doc.ln) {
            let line = |k| cells_at(&doc.ln, i * 16 + k);
            if !inserted && line(4) > top {
                inserted = true;
                // Keep each purchase together. Separate summary cells have independent anchors.
                for pair in replacements[..4]
                    .chunks_exact(2)
                    .chain(replacements[4..].chunks_exact(1))
                {
                    let first = wd_count(&mut wd);
                    let [l, t, _, b] = pair[0].1;
                    let [_, y, r, d] = pair[pair.len() - 1].1;
                    let row = ln_new(
                        &mut ln,
                        1,
                        l,
                        t.min(y),
                        r,
                        b.max(d),
                        l,
                        b,
                        r,
                        d,
                        0,
                        0,
                        first,
                        pair.len() as i32,
                    );
                    for &(_, [l, t, r, b], at, len) in pair {
                        wd_new(&mut wd, 1, l, t, r, b, l, b, r, b, 0, 0, at, len, row, 0, 0);
                    }
                }
            }
            let first = wd_count(&mut wd);
            for j in line(11)..line(11) + line(12) {
                let word = |k| cells_at(&doc.wd, j * 24 + k);
                if rd_scope(&mut boxes, word(1), word(2), word(3), word(4)) == 2 {
                    continue;
                }
                for k in 0..24 {
                    cells_push(&mut wd, if k == 13 { ln_count(&mut ln) } else { word(k) });
                }
            }
            let count = wd_count(&mut wd) - first;
            if count > 0 {
                for k in 0..16 {
                    cells_push(
                        &mut ln,
                        match k {
                            11 => first,
                            12 => count,
                            _ => line(k),
                        },
                    );
                }
            }
        }
        assert!(inserted);
        doc.wd = wd;
        doc.ln = ln;
        // Keep a complete partition of the original reading into retained
        // IDs and displaced alternatives. Only the processing view changes.
        let get = |i: i32, k: i32| cells_at(w, 19 * i + k);
        let mut record = |i: i32, kind: &str| {
            if !evidence.is_empty() {
                evidence.push(',');
            }
            write!(evidence,r#"{{"id":{i},"kind":"{kind}","page":1,"run":{},"line":{},"confidence":{},"box":[{},{},{},{}],"text":"#,get(i,16),get(i,13),get(i,14),get(i,1),get(i,2),get(i,3),get(i,4)).unwrap();
            js_str(&mut evidence, &mut doc.et, get(i, 11), get(i, 12));
            evidence.push('}');
        };
        let mut ids = Cells::new();
        let mut projected = Cells::new();
        let line = (0..n).map(|i| get(i, 13)).max().unwrap() + 1;
        inserted = false;
        for i in 0..n {
            if !inserted && get(i, 4) > top {
                inserted = true;
                for (j, &(id, _, _, len)) in replacements.iter().enumerate() {
                    let at = cells_len(&projected);
                    cells_push(&mut ids, id);
                    for k in 0..19 {
                        cells_push(&mut projected, get(id, k));
                    }
                    cells_set(&mut projected, at + 16, 0);
                    cells_set(&mut projected, at + 13, line + (j / 2) as i32);
                    cells_set(&mut projected, at + 12, len);
                }
            }
            if i == sub {
                continue;
            }
            if rd_scope(&mut boxes, get(i, 1), get(i, 2), get(i, 3), get(i, 4)) != 0 {
                record(i, "alternative");
            } else {
                cells_push(&mut ids, i);
                for k in 0..19 {
                    cells_push(&mut projected, get(i, k));
                }
            }
        }
        assert!(inserted);
        for id in n..n + 7 {
            record(id, "crop");
        }
        let mut layout = reading.reconstruct().unwrap();
        layout.words = projected;
        port::cells_drop(&mut layout.links, 0);
        rd_layout(&mut layout.words, &mut layout.text, &mut layout.links);
        let rows = processing::PriceRows {
            original_count: n,
            source_ids: ids,
            reread_run: run,
            evidence,
        };
        let result = reading::Reading::bind(layout, &mut dict, Some(rows), None).unwrap();
        let index: usize = cases.next().unwrap().parse().unwrap();
        let output = directory.join(format!("{index}.json"));
        std::fs::write(output, result.to_json()).unwrap();
        std::fs::write(
            directory.join(format!("{index}.html")),
            result.to_html(&HtmlOptions::default()),
        )
        .unwrap();
    }
}
