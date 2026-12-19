use emon_financial_marks::FinancialEmbedding;
use serde_json::{json, Value};

fn manifest() -> Value {
    json!({
        "format": "emon-label-embedding/1",
        "model": "projection-fixture",
        "buckets": 16,
        "dimensions": 4,
        "weight_scale": 0.017,
        "weights_sha256": "d05c9e03509d9dca5373479b0cad2e776e1eda37e12952d6c0d891b6fbfaedf2"
    })
}

fn fixture() -> Vec<u8> {
    (0..64).map(|i| (i * 53 + 191) as u8).collect()
}

fn assert_vector(projection: &FinancialEmbedding, label: &str, expected: [f64; 4]) {
    let vector = projection.embed(label).unwrap();
    assert_eq!(vector.len(), expected.len());
    for (actual, expected) in vector.iter().zip(expected) {
        assert!(
            (actual - expected).abs() < 1e-12,
            "{label}: {actual} != {expected}"
        );
    }
    assert!(
        (vector.iter().map(|value| value * value).sum::<f64>() - 1.0).abs() < 2e-6,
        "{label}"
    );
}

#[test]
fn int8_projection_matches_the_javascript_and_python_fixture() {
    let projection =
        FinancialEmbedding::load(manifest().to_string().as_bytes(), &fixture()).unwrap();
    assert_eq!(projection.model_id(), "projection-fixture");
    assert_eq!(projection.dimensions(), 4);
    for (label, expected) in [
        (
            "Total",
            [
                -0.5515216048806906,
                -0.09311403706669807,
                -0.09311403706669807,
                0.8237010985612869,
            ],
        ),
        (
            "TOTAL A PAGAR",
            [
                -0.7269746121019125,
                0.1781190810725093,
                0.022782613523304462,
                0.6627688501030207,
            ],
        ),
        (
            "Samlet beløb",
            [
                -0.0571745028719306,
                -0.34304701909422874,
                0.8347477484494448,
                -0.42690289951860905,
            ],
        ),
        (
            "YHTEENSA\u{0308}",
            [
                0.8442814731970429,
                -0.05524941999465227,
                -0.07078841514885426,
                -0.5283233597874641,
            ],
        ),
        (
            "KAẞENBON",
            [
                0.04772793687880039,
                0.67879918217659,
                -0.7265273481607437,
                -0.09545610193163157,
            ],
        ),
        (
            "合　計",
            [
                0.23663157504051924,
                0.38078645057976246,
                0.5249413251876831,
                -0.7234942335635424,
            ],
        ),
        (
            "𠀀 𠀀",
            [
                -0.6225290102884173,
                0.052423412911593914,
                0.7273760121315718,
                0.2839606162160635,
            ],
        ),
        (
            "14:35",
            [
                -0.2620238810777664,
                0.7635446609929204,
                0.2715089153498411,
                -0.5240477630868554,
            ],
        ),
    ] {
        assert_vector(&projection, label, expected);
    }
    assert_eq!(projection.embed("Ｔｏｔａｌ"), projection.embed("Total"));
    for label in ["", "🧾", &"𠀀".repeat(121)] {
        assert_eq!(projection.embed(label), None);
    }
}

#[test]
fn per_axis_scales_and_bias_match_the_javascript_and_ridge_fixture() {
    let mut manifest = manifest();
    manifest.as_object_mut().unwrap().remove("weight_scale");
    manifest["weight_scales"] = json!([0.031, 0.1, 0.05, 0.012]);
    manifest["bias"] = json!([0.075, -0.2, 0.99, 0.0]);
    let projection = FinancialEmbedding::load(manifest.to_string().as_bytes(), &fixture()).unwrap();
    for (label, expected) in [
        (
            "Total",
            [
                -0.7493293583393097,
                -0.4809623630717397,
                0.08928501326590776,
                0.44632858596742153,
            ],
        ),
        (
            "TOTAL A PAGAR",
            [
                -0.747845440171659,
                0.565009000711143,
                0.22186919674277306,
                0.2688235342502594,
            ],
        ),
        (
            "Samlet beløb",
            [
                -0.014147074893116951,
                -0.5658916458487511,
                0.8205427788197994,
                -0.07922475412487984,
            ],
        ),
    ] {
        assert_vector(&projection, label, expected);
    }
    assert_eq!(projection.embed("---"), None);
}

#[test]
fn weight_snapshot_and_zero_projection() {
    let mut weights = fixture();
    let mut manifest = manifest();
    let projection = FinancialEmbedding::load(manifest.to_string().as_bytes(), &weights).unwrap();
    let reference = projection.embed("Total").unwrap();
    let mut disposable = projection.embed("Total").unwrap();
    disposable.fill(0.0);
    manifest["weight_scale"] = json!(f64::MAX);
    let rescaled = FinancialEmbedding::load(manifest.to_string().as_bytes(), &weights).unwrap();
    weights.fill(0);
    assert_eq!(projection.embed("Total").unwrap(), reference);
    assert_eq!(rescaled.embed("Total").unwrap(), reference);

    manifest["weights_sha256"] =
        json!("f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b");
    let zero = FinancialEmbedding::load(manifest.to_string().as_bytes(), &weights).unwrap();
    assert_eq!(zero.embed("Total"), None);
}

#[test]
fn verifies_format_shape_scales_bias_and_digest() {
    let weights = fixture();
    for (field, invalid) in [
        ("format", json!("emon-financial-label-pack/1")),
        ("model", json!("bad\n")),
        ("buckets", json!(0)),
        ("buckets", json!(6)),
        ("buckets", json!(65537)),
        ("dimensions", json!(1.5)),
        ("dimensions", json!(257)),
        ("weight_scale", json!(0)),
        ("weight_scale", json!(null)),
        ("weight_scales", json!([1, 1, 1, 1])),
        ("bias", json!([0, 0, 0])),
        ("bias", json!([0, 0, 0, null])),
        ("weights_sha256", json!("x".repeat(64))),
    ] {
        let mut manifest = manifest();
        manifest[field] = invalid;
        let err = FinancialEmbedding::load(manifest.to_string().as_bytes(), &weights).unwrap_err();
        assert!(err.0.contains("embedding manifest"), "{field}: {err}");
    }
    let manifest = manifest().to_string();
    let err = FinancialEmbedding::load(manifest.as_bytes(), &weights[1..]).unwrap_err();
    assert!(err.0.contains("weight length"));
    let err = FinancialEmbedding::load(manifest.as_bytes(), &[0; 64]).unwrap_err();
    assert!(err.0.contains("checksum mismatch"));
}
