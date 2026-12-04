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
        (vector.iter().map(|value| value * value).sum::<f64>() - 1.0).abs() < 1e-12,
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
                -0.551521597251425,
                -0.09311403589959123,
                -0.09311403589959123,
                0.8237010868040763,
            ],
        ),
        (
            "TOTAL A PAGAR",
            [
                -0.7269745582474839,
                0.17811912253357157,
                0.022782678463596363,
                0.6627688280318942,
            ],
        ),
        (
            "Samlet beløb",
            [
                -0.057174499862691304,
                -0.34304699917614784,
                0.834747697995293,
                -0.42690293230809506,
            ],
        ),
        (
            "YHTEENSA\u{0308}",
            [
                0.8442813447092694,
                -0.055249494950299835,
                -0.07078841540507166,
                -0.5283232954622422,
            ],
        ),
        (
            "KAẞENBON",
            [
                0.04772806710598294,
                0.6787991766184239,
                -0.7265272437244069,
                -0.09545613421196587,
            ],
        ),
        (
            "合　計",
            [
                0.2366315616796612,
                0.3807864210937077,
                0.5249412805077541,
                -0.7234942000780445,
            ],
        ),
        (
            "𠀀 𠀀",
            [
                -0.6225289909534403,
                0.05242349397502655,
                0.7273759789034933,
                0.2839605923647271,
            ],
        ),
        (
            "14:35",
            [
                -0.26202385848165016,
                0.763544637385442,
                0.27150888503302206,
                -0.5240477169633003,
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
                -0.7493290877315237,
                -0.4809622427823542,
                0.08928522897035238,
                0.44632878820990474,
            ],
        ),
        (
            "TOTAL A PAGAR",
            [
                -0.7478452572206578,
                0.5650089313679258,
                0.22186998397320346,
                0.26882352750228744,
            ],
        ),
        (
            "Samlet beløb",
            [
                -0.014147286173468812,
                -0.5658914469387525,
                0.8205425980611912,
                -0.07922480257142536,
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
