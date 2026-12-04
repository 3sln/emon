use std::collections::BTreeMap;

use emon::{Config, Engine, HtmlOptions, Input, JsonOptions, Options, Output};
use emon_financial_marks::{
    annotate_embedding_model, load_bundled_financial_embedding, EmbeddingRule, EmbeddingTerm,
    FinancialEmbeddingRecognizer, MarkSource,
};

fn main() {
    let input =
        std::fs::read(std::env::args_os().nth(1).expect("invoice PDF")).expect("read invoice");
    let engine = Engine::new(Config::default());
    let original = engine
        .convert(Input::bytes(input), &Options::default())
        .expect("convert invoice");
    let rule = EmbeddingRule {
        include: vec![EmbeddingTerm {
            text: "Invoice".into(),
            min_cosine: 0.95,
        }],
        exclude: Vec::new(),
    };
    let veto = EmbeddingRule {
        include: rule.include.clone(),
        exclude: rule.include.clone(),
    };
    let recognizer = FinancialEmbeddingRecognizer::new(
        load_bundled_financial_embedding().expect("load bundled embedding"),
        BTreeMap::from([
            ("invoice".into(), rule.clone()),
            ("title".into(), rule),
            ("ignored".into(), veto),
        ]),
    )
    .expect("configure tags");
    let source = MarkSource::new("financial").expect("valid source");
    let annotated =
        annotate_embedding_model(&original, &recognizer, source).expect("annotate invoice");
    let json = Output::Json(JsonOptions::default());
    let html = Output::Html(HtmlOptions::default());
    let marked = annotated.serialize(&json);
    assert!(marked.contains("\"tag\":\"invoice\",\"source\":\"financial\""));
    assert!(marked.contains("\"tag\":\"title\",\"source\":\"financial\""));
    assert!(!marked.contains("\"tag\":\"ignored\""));
    assert!(annotated.serialize(&html).contains("data-emon-marks="));
    assert!(!original.serialize(&json).contains("\"marks\":"));
    assert_eq!(
        annotate_embedding_model(&annotated, &recognizer, source)
            .unwrap()
            .serialize(&json),
        marked
    );
    println!("Bundled Rust embedding annotated invoice JSON and HTML");
}
