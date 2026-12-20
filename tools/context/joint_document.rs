// Offline only. Reconstruct the same document with the independently checked
// candidates from tools/context/joint_rows.mjs. Never schedule this in the SDK.
#[test]
#[ignore = "requires local Apple Vision and a private joint-row replay"]
fn joint_document_probe() {
    use crate::processing::{PriceReread, PurchaseReread};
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

        let expected = cases.next().unwrap();
        assert!(
            reading.to_json().trim() == std::fs::read_to_string(expected).unwrap().trim(),
            "stale crop inputs"
        );
        let sub: i32 = cases.next().unwrap().parse().unwrap();
        assert!((0..n).contains(&sub));

        let mut crop = |line| {
            let mut parts = cases.next().unwrap().splitn(5, ' ');
            PriceReread {
                bounds: std::array::from_fn(|_| parts.next().unwrap().parse().unwrap()),
                text: parts.next().unwrap(),
                confidence: 0,
                line,
            }
        };
        let items = [(crop(0), crop(1)), (crop(2), crop(3))];
        let mut region = PurchaseReread {
            items: &items,
            subtotal_word: sub,
            subtotal: crop(4),
            total_label: crop(5),
            total: crop(6),
        };
        let original = region.total.text;
        region.total.text = "0.01";
        assert!(purchase_region(&mut reading, &mut dict, &region).is_none());
        assert_eq!(reading.word_count(), n);
        region.total.text = original;
        let original = region.total_label.bounds;
        region.total_label.bounds[0] = -1;
        assert!(purchase_region(&mut reading, &mut dict, &region).is_none());
        assert_eq!(reading.word_count(), n);
        region.total_label.bounds = original;
        let result = reading
            .resolve_with_purchase_rows(&mut dict, &region)
            .unwrap();
        assert!(result.index.price_rows.is_some());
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
