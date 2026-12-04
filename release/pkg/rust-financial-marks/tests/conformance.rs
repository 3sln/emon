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
fn slash_separated_reference_exposes_the_following_structured_label() {
    let text = "Kuitti nro: 13041 / Ostopäivä 27.03.2023";
    let candidates = label_candidates(7, text);
    let label = candidates
        .iter()
        .find(|candidate| candidate.text == "Ostopäivä")
        .unwrap();
    let expected_start = text.chars().position(|ch| ch == 'O').unwrap();
    assert_eq!((label.start, label.length), (expected_start as i32, 9));
    assert!(candidates
        .iter()
        .any(|candidate| candidate.text == "Kuitti nro"));

    for near_miss in [
        "Kuitti nro: 13041/Ostopäivä 27.03.2023",
        "Kuitti nro: 13041 / Ostopäivä",
        "Kuitti nro: 13041 / Ostopäivä 27.03",
        "Kuitti nro: ABC13041 / Ostopäivä 27.03.2023",
        "Kuitti nro: 12345678901234567 / Ostopäivä 27.03.2023",
    ] {
        assert!(
            !label_candidates(7, near_miss)
                .iter()
                .any(|candidate| candidate.text == "Ostopäivä"),
            "invalid slash reference exposed a label: {near_miss}"
        );
    }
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

#[test]
fn text_break_candidates_require_adjacent_ascii_delimiter_anchor_and_deduplicate() {
    let text = "🧾 Cashier: USER Date  \t: 12/05/2026";
    let start = text.chars().position(|ch| ch == 'D').unwrap();
    let candidates = label_candidates_with_breaks(9, text, Some(&[start]));
    let date_spans = candidates
        .iter()
        .filter(|candidate| candidate.text == "Date")
        .map(|candidate| (candidate.start, candidate.length))
        .collect::<Vec<_>>();
    assert_eq!(date_spans, [(start as i32, 4)]);

    let newline = "🧾 Cashier: USER Date\n: 12/05/2026";
    let start = newline.chars().position(|ch| ch == 'D').unwrap();
    let candidates = label_candidates_with_breaks(9, newline, Some(&[start]));
    assert!(!candidates.iter().any(|candidate| candidate.text == "Date"));

    let ordinary = "Date: 12/05/2026";
    let candidates = label_candidates_with_breaks(9, ordinary, Some(&[5]));
    assert_eq!(
        candidates
            .iter()
            .filter(|candidate| candidate.text == "Date")
            .count(),
        1,
        "ordinary and fragment spans are deduplicated by scalar start/length"
    );

    let dotted = "Cashier: Total. 31";
    let candidates = label_candidates_with_breaks(9, dotted, Some(&[9, 15]));
    assert!(candidates
        .iter()
        .any(|candidate| candidate.text == "Total." && candidate.start == 9));

    for text in [
        "Cashier: Total: 31",
        "Cashier: Total\r: 31",
        "Cashier: Total\n: 31",
    ] {
        let candidates = label_candidates_with_breaks(9, text, Some(&[9, 14]));
        assert!(!candidates.iter().any(|candidate| candidate.text == "Total"));
    }
}

#[test]
fn paired_leading_labels_require_valid_layout_and_numeric_row_context() {
    let text = "Dato\tHo\u{0307}ra\tKøbsdato 06.03.2026 12:35 42";
    let breaks = [5, 11, 20];
    let candidates = label_candidates_with_breaks(9, text, Some(&breaks));
    let paired = candidates
        .iter()
        .filter(|candidate| ["Dato", "Ho\u{0307}ra"].contains(&candidate.text.as_str()))
        .map(|candidate| (candidate.text.as_str(), candidate.start, candidate.length))
        .collect::<Vec<_>>();
    assert_eq!(paired, [("Dato", 0, 4), ("Ho\u{0307}ra", 5, 5)]);

    for (text, breaks) in [
        ("Dato\tHora\tKøbsdato 06.03.2026 12:35 42", vec![5, 10]),
        ("Dato\tHora\tKøbsdato 06.03.2026 12:35 x", vec![5, 10, 18]),
        ("Dato\tHora\tKøbsdato\n06.03.2026 12:35 42", vec![5, 10, 18]),
        ("D\tHora\tKøbsdato 06.03.2026 12:35 42", vec![2, 7, 15]),
        (
            "Dato\tHora\u{00a0}Købsdato 06.03.2026 12:35 42",
            vec![5, 10, 20],
        ),
    ] {
        let candidates = label_candidates_with_breaks(9, text, Some(&breaks));
        assert!(
            !candidates.iter().any(|candidate| {
                (candidate.start, candidate.length) == (0, 4)
                    || (candidate.start, candidate.length) == (5, 4)
            }),
            "invalid paired-label layout was accepted: {text:?}"
        );
    }
}

#[test]
fn equals_delimited_labels_require_two_spaced_alpha_fields_on_one_line() {
    let candidates = label_candidates(12, "Total = Subtotal = VAT =");
    let fields = candidates
        .iter()
        .map(|candidate| candidate.text.as_str())
        .filter(|text| ["Total", "Subtotal", "VAT"].contains(text))
        .collect::<Vec<_>>();
    assert_eq!(fields, ["Total", "Subtotal", "VAT"]);

    let emoji = label_candidates(12, "🧾 = Total = Subtotal = VAT =");
    let total = emoji
        .iter()
        .find(|candidate| candidate.text == "Total")
        .unwrap();
    assert_eq!((total.start, total.length), (4, 5));

    for text in ["x = y = z =", "Ab = c =", "Total= Subtotal= VAT="] {
        let candidates = label_candidates(12, text);
        assert!(
            !candidates.iter().any(|candidate| {
                ["x", "y", "z", "Ab", "c", "Total", "Subtotal", "VAT"]
                    .contains(&candidate.text.as_str())
            }),
            "unqualified equals row produced a field candidate: {text}"
        );
    }

    let separate_lines = label_candidates(12, "Total =\nSubtotal = VAT =");
    assert!(!separate_lines
        .iter()
        .any(|candidate| candidate.text == "Total"));
}

#[test]
fn cell_quantity_prefix_requires_valid_break_at_label_and_single_line() {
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
    let text = "2 Total due 35.00";

    let cell_marks = recognizer.recognize_model_text(5, text, Some(&[2]), true);
    assert_eq!(
        cell_marks.len(),
        1,
        "overlapping ordinary quantity span is removed"
    );
    assert_eq!((cell_marks[0].start, cell_marks[0].length), (2, 9));

    let ordinary_marks = recognizer.recognize_model_text(5, text, Some(&[2]), false);
    assert_eq!(ordinary_marks.len(), 1);
    assert_eq!((ordinary_marks[0].start, ordinary_marks[0].length), (0, 11));
    for marks in [
        recognizer.recognize_model_text(5, text, Some(&[3]), true),
        recognizer.recognize_model_text(5, "2 Total due\n35.00", Some(&[2]), true),
    ] {
        assert_eq!(marks.len(), 1);
        assert_eq!((marks[0].start, marks[0].length), (0, 11));
    }
}

#[test]
fn spaced_dash_is_a_boundary_only_before_a_structured_numeric_run() {
    for (line, text, start, length) in [
        ("Kl. — 19:53", "Kl.", 0, 3),
        ("🧾 Uhr\t–\t19:53", "🧾 Uhr", 0, 5),
        ("Kl.— 19:53", "Kl.—", 0, 4),
        ("Kl. —: 19:53", "Kl. —", 0, 5),
        ("Kl. — 19.53", "Kl. —", 0, 5),
    ] {
        let candidates = label_candidates(7, line);
        assert_eq!(
            candidates
                .iter()
                .map(|label| (label.text.as_str(), label.start, label.length))
                .collect::<Vec<_>>(),
            [(text, start, length)],
            "{line}",
        );
    }
}

#[test]
fn merged_fields_after_space_separated_reference_keep_their_printed_spans() {
    let line = "🧾 Kassanr 1 Datum 2010-04-18 = Kvittonr 180 Tid 19:18 Kassör";
    let candidates = label_candidates(3, line);
    let found: Vec<_> = candidates
        .iter()
        .map(|label| (label.text.as_str(), label.start, label.length))
        .collect();
    assert_eq!(found, [("Datum", 12, 5), ("Tid", 44, 3), ("Kassör", 54, 6)]);
}

#[test]
fn line_breaks_and_attached_numbers_preserve_label_boundaries() {
    for (line, start) in [("Foo\rTid: 19:18", 4), ("Foo\r\nTid: 19:18", 5)] {
        assert!(label_candidates(3, line)
            .iter()
            .any(|label| label.text == "Tid" && label.start == start));
    }
    assert!(!label_candidates(3, "Datum19:18")
        .iter()
        .any(|label| label.text == "Datum"));
}
