#![cfg(feature = "classifier-reference")]

use std::collections::HashMap;

use emon_financial_marks::{
    blake2s32, label_candidates, label_candidates_with_breaks, normalize_label, FinancialPack,
    FinancialRecognizer, LabelCandidate, MarkAliases,
};
use serde_json::json;
use sha2::Digest;

fn fixture() -> Vec<u8> {
    (0..24).map(|i| ((i * 53 + 191) % 256) as u8).collect()
}

fn head_manifest(weights: &[u8]) -> serde_json::Value {
    json!({
        "buckets": 8,
        "roles": ["unknown", "payable_total", "tax"],
        "bias": [0.2, -0.1, 0.3],
        "weight_scale": 0.013,
        "sha256": sha2::Sha256::digest(weights).iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
        "payable_min_probability": 0.5,
        "payable_min_margin": 0.2
    })
}

#[test]
fn blake2s_four_byte_references_match() {
    for (input, expected) in [
        ("", 1_188_227_382),
        ("Total", 900_183_289),
        (&"a".repeat(64), 186_755_839),
        (&"a".repeat(65), 2_396_155_345),
        (&"a".repeat(513), 107_455_126),
    ] {
        assert_eq!(blake2s32(input.as_bytes()), expected, "{input:?}");
    }
}

#[test]
fn feature_scores_match_javascript_and_dart_fixtures() {
    let weights = fixture();
    let manifest = head_manifest(&weights);
    let pack_manifest = json!({
        "format": "emon-financial-label-pack/1",
        "model": "fixture-v1",
        "heads": { "financial_roles": { "offset": 0, "length": 24, "model": manifest } }
    });
    let pack = FinancialPack::load(pack_manifest.to_string().as_bytes(), &weights).unwrap();
    let model = &pack.financial_roles;
    let fixtures: [(&str, [f64; 3]); 8] = [
        (
            "Total",
            [0.7871840171174231, 0.04806056767678067, 0.16475541520579612],
        ),
        (
            "Samlet beløb",
            [0.7040926366932252, 0.043491770025995566, 0.2524155932807792],
        ),
        (
            "Att betala",
            [0.4425808143216439, 0.06829174079183722, 0.48912744488651894],
        ),
        (
            "YHTEENSÄ",
            [0.12270216261532439, 0.5574385473816027, 0.31985929000307295],
        ),
        (
            "TOTAL A PAGAR",
            [0.5342328828111885, 0.24306571868146765, 0.2227013985073439],
        ),
        (
            "KAẞENBON",
            [
                0.4677629076220764,
                0.049046306050258094,
                0.48319078632766554,
            ],
        ),
        (
            "合　計",
            [0.2693750630563864, 0.6699986959976102, 0.060626240946003336],
        ),
        (
            "𠀀 𠀀",
            [
                0.16944659433793052,
                0.056647585271913665,
                0.7739058203901559,
            ],
        ),
    ];
    for (text, expected) in fixtures {
        let actual = model.score(text).unwrap();
        for (got, want) in actual.iter().zip(expected) {
            assert!((got - want).abs() < 1e-12, "{text}: {got} != {want}");
        }
    }
    assert_eq!(model.score("🧾"), None);
    assert_eq!(model.score(&"a".repeat(121)), None);
}

#[test]
fn pack_loader_checks_head_ranges_and_checksums() {
    let weights = fixture();
    let model = head_manifest(&weights);
    let manifest = json!({
        "format": "emon-financial-label-pack/1",
        "model": "fixture-v1",
        "heads": { "financial_roles": { "offset": 0, "length": 24, "model": model } }
    });
    let pack = FinancialPack::load(manifest.to_string().as_bytes(), &weights).unwrap();
    assert_eq!(pack.id, "fixture-v1");
    let bad = json!({
        "format": "emon-financial-label-pack/1",
        "model": "fixture-v1",
        "heads": { "financial_roles": { "offset": 1, "length": 23, "model": head_manifest(&weights) } }
    });
    assert!(FinancialPack::load(bad.to_string().as_bytes(), &weights).is_err());
    let mut corrupt = weights.clone();
    corrupt[0] ^= 1;
    assert!(
        FinancialPack::load(manifest.to_string().as_bytes(), &corrupt)
            .unwrap_err()
            .0
            .contains("checksum mismatch")
    );
}

#[test]
fn alias_recognition_preserves_scalar_spans_and_rejects_numeric_text() {
    let weights = fixture();
    let model_manifest = head_manifest(&weights);
    let pack_manifest = json!({
        "format": "emon-financial-label-pack/1",
        "model": "fixture-v1",
        "heads": { "financial_roles": { "offset": 0, "length": 24, "model": model_manifest } }
    });
    let pack = FinancialPack::load(pack_manifest.to_string().as_bytes(), &weights).unwrap();
    let aliases: MarkAliases = HashMap::from([("tax".to_owned(), vec!["Tax".to_owned()])]);
    let recognizer = FinancialRecognizer::new(pack, &aliases);
    let candidate = LabelCandidate {
        node_id: 4,
        text: "Tax".into(),
        start: 3,
        length: 3,
    };
    assert_eq!(recognizer.recognize(&candidate).unwrap().tag, "tax");
    let numeric = LabelCandidate {
        text: "14:35".into(),
        ..candidate
    };
    assert!(recognizer.recognize(&numeric).is_none());
}

#[test]
fn nfkc_casefold_and_cjk_join_match_reference() {
    assert_eq!(normalize_label("KAẞENBON"), "kassenbon");
    assert_eq!(normalize_label("合　計"), "合計");
    assert_eq!(normalize_label("Straße"), "strasse");
    assert_eq!(normalize_label("ﬃ"), "ffi");
}

#[test]
fn punctuation_candidates_extract_labels_without_scanning_values() {
    let text = "Fecha: 31/12/2011 Hora: 12:41";
    let candidates = label_candidates(7, text);
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect::<Vec<_>>(),
        ["Fecha", "Hora"]
    );
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| (candidate.start, candidate.length))
            .collect::<Vec<_>>(),
        [(0, 5), (18, 4)]
    );
}

#[test]
fn text_breaks_split_fragments_and_preserve_unicode_scalar_offsets() {
    let text = "🧾 Cashier: USER Time: 12:41";
    let start = text.chars().position(|ch| ch == 'T').unwrap();
    let candidates = label_candidates_with_breaks(9, text, Some(&[start]));
    let time = candidates
        .iter()
        .find(|candidate| candidate.text == "Time")
        .unwrap();
    assert_eq!((time.start, time.length), (start as i32, 4));
    assert!(!candidates.iter().any(|candidate| candidate.text == "12:41"));

    // A malformed group is ignored as a whole: process the original unsplit block.
    let malformed = label_candidates_with_breaks(9, text, Some(&[start, start]));
    assert_eq!(malformed, label_candidates(9, text));
}

fn spans(candidates: &[LabelCandidate]) -> Vec<(&str, i32, i32)> {
    candidates
        .iter()
        .map(|candidate| (candidate.text.as_str(), candidate.start, candidate.length))
        .collect()
}

#[test]
fn values_strong_punctuation_and_wide_gaps_end_a_label_whatever_follows_it() {
    for (line, expected) in [
        (
            "GRAND TOTAL  $45.00 VISA",
            vec![("GRAND TOTAL", 0, 11), ("VISA", 20, 4)],
        ),
        (
            "TOTAL 12.34 CHANGE 0.66",
            vec![("TOTAL", 0, 5), ("CHANGE", 12, 6)],
        ),
        (
            "TAX(6%): 1.63 TOTAL: 28,78",
            vec![("TAX", 0, 3), ("TOTAL", 14, 5)],
        ),
        ("Kl. — 19:53", vec![("Kl.", 0, 3)]),
        ("Sales — East", vec![("Sales", 0, 5), ("East", 8, 4)]),
        (
            "Total = Subtotal = VAT =",
            vec![("Total", 0, 5), ("Subtotal", 8, 8), ("VAT", 19, 3)],
        ),
        ("Foo\r\nTid: 19:18", vec![("Foo", 0, 3), ("Tid", 5, 3)]),
        (
            "Kuitti nro: 13041 / Ostopäivä 27.03.2023",
            vec![("Kuitti nro", 0, 10), ("Ostopäivä", 20, 9)],
        ),
        (
            "🧾 Kassanr 1 Datum 2010-04-18 = Kvittonr 180 Tid 19:18 Kassör",
            vec![
                ("Kassanr", 2, 7),
                ("Datum", 12, 5),
                ("Kvittonr", 31, 8),
                ("Tid", 44, 3),
                ("Kassör", 54, 6),
            ],
        ),
        ("Balance Due", vec![("Balance Due", 0, 11)]),
        ("Food & Drink 3.00", vec![("Food & Drink", 0, 12)]),
    ] {
        assert_eq!(spans(&label_candidates(7, line)), expected, "{line:?}");
    }
}

#[test]
fn ocr_glued_digits_and_currency_codes() {
    for (line, expected) in [
        // One digit between letters is an OCR letter confusion, not a value.
        ("T0TAL 5,00", vec![("T0TAL", 0, 5)]),
        // A structured value glued to a label still ends it; a bare code does not.
        ("Datum19:18", vec![("Datum", 0, 5)]),
        ("TID32870069", vec![("TID32870069", 0, 11)]),
        // A trailing currency code may belong to the caption or to the amount.
        (
            "ATT BETALA SEK 68.00",
            vec![("ATT BETALA SEK", 0, 14), ("ATT BETALA", 0, 10)],
        ),
        (
            "Grand Total (RM): 46.65",
            vec![("Grand Total (RM)", 0, 16), ("Grand Total", 0, 11)],
        ),
        ("Total RM42. 88", vec![("Total RM", 0, 8), ("Total", 0, 5)]),
        ("TOTAL (€) 6,60", vec![("TOTAL (€)", 0, 9)]),
        ("合計¥1,234", vec![("合計", 0, 2)]),
        (
            "２ Total (Iva incluido)",
            vec![("Total (Iva incluido)", 2, 20)],
        ),
    ] {
        assert_eq!(spans(&label_candidates(7, line)), expected, "{line:?}");
    }
}

#[test]
fn long_or_prose_like_text_is_not_a_label_candidate() {
    for text in [
        "Thank you for shopping with us and we hope to see you again soon",
        "Returns accepted within 30 days with original receipt. Exchanges only. Thank you.",
        "Total amount includes all taxes and service charges 12.00",
        "x = y = z =",
    ] {
        assert!(label_candidates(7, text).is_empty(), "{text:?}");
    }
    assert!(label_candidates(-1, "Total").is_empty());
}

#[test]
fn layout_breaks_end_labels_and_malformed_breaks_are_ignored() {
    let text = "Dato Tid Butik KS BON NR 10.07.22 18:42:22 94 66 11";
    let candidates = label_candidates_with_breaks(9, text, Some(&[5, 9, 43]));
    assert_eq!(
        spans(&candidates),
        [("Dato", 0, 4), ("Tid", 5, 3), ("Butik KS BON NR", 9, 15)]
    );
    let quantity = label_candidates_with_breaks(9, "2 Total due 35.00", Some(&[2]));
    assert_eq!(spans(&quantity), [("Total due", 2, 9)]);
    let malformed = label_candidates_with_breaks(9, "Receipt Date: 1", Some(&[8, 8]));
    assert_eq!(malformed, label_candidates(9, "Receipt Date: 1"));
    assert_eq!(spans(&malformed), [("Receipt Date", 0, 12)]);
}

#[test]
fn recognizer_marks_the_label_span_without_the_quantity_or_value() {
    let weights = fixture();
    let manifest = json!({
        "format": "emon-financial-label-pack/1",
        "model": "quantity-prefix-fixture",
        "heads": {
            "financial_roles": {
                "offset": 0,
                "length": 24,
                "model": {
                    "roles": ["unknown", "payable_total", "tax"],
                    "buckets": 8,
                    "bias": [0.2, -0.1, 0.3],
                    "weight_scale": 0.013,
                    "sha256": sha2::Sha256::digest(&weights)
                        .iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
                    "payable_min_probability": 0.5,
                    "payable_min_margin": 0.2
                }
            }
        }
    });
    let pack = FinancialPack::load(manifest.to_string().as_bytes(), &weights).unwrap();
    let aliases = HashMap::from([(
        "payable_total".to_owned(),
        vec!["Total due".to_owned(), "2 Total due".to_owned()],
    )]);
    let recognizer = FinancialRecognizer::new(pack, &aliases);
    for (text, breaks, is_cell) in [
        ("2 Total due 35.00", Some(&[2][..]), true),
        ("2 Total due 35.00", Some(&[2][..]), false),
        ("2 Total due\n35.00", None, true),
    ] {
        let marks = recognizer.recognize_model_text(5, text, breaks, is_cell);
        assert_eq!(marks.len(), 1, "{text:?}");
        assert_eq!((marks[0].start, marks[0].length), (2, 9), "{text:?}");
    }
}

// The shared candidate cases (test/marks/candidates.txt), held by kin/markspantest.kin on every core target: this
// package's finder must give the same spans. The file is the repository's, so a packaged crate skips it.
#[test]
fn every_row_of_the_shared_candidate_cases() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../test/marks/candidates.txt");
    let Ok(cases) = std::fs::read_to_string(&path) else {
        eprintln!("skipped: {} is not here", path.display());
        return;
    };
    let mut rows = 0;
    for line in cases
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.split(';').collect();
        let text: String = fields[0]
            .split_whitespace()
            .map(|hex| char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap())
            .collect();
        let breaks: Vec<usize> = fields[1]
            .split_whitespace()
            .map(|b| b.parse().unwrap())
            .collect();
        let want: Vec<i32> = fields[2]
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let got: Vec<i32> = label_candidates_with_breaks(1, &text, Some(&breaks))
            .iter()
            .flat_map(|c| [c.start, c.length])
            .collect();
        assert_eq!(got, want, "{text:?} {breaks:?}");
        rows += 1;
    }
    assert!(rows > 80, "the file has its rows");
}
