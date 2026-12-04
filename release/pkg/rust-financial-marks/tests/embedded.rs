#![cfg(feature = "embedded-model")]

use std::collections::BTreeMap;

use emon_financial_marks::{
    load_bundled_financial_embedding, EmbeddingRule, EmbeddingTerm, FinancialEmbeddingRecognizer,
};

#[test]
fn staged_embedding_emits_independent_tags() {
    let projection = load_bundled_financial_embedding().unwrap();
    assert!(!projection.model_id().is_empty());
    let rule = EmbeddingRule {
        include: vec![EmbeddingTerm {
            text: "Amount Due".into(),
            min_cosine: 0.95,
        }],
        exclude: Vec::new(),
    };
    let veto = EmbeddingRule {
        include: rule.include.clone(),
        exclude: rule.include.clone(),
    };
    let scorer = FinancialEmbeddingRecognizer::new(
        projection,
        BTreeMap::from([
            ("receipt/payable".into(), rule.clone()),
            ("receipt/total".into(), rule),
            ("ignored".into(), veto),
        ]),
    )
    .unwrap();
    assert_eq!(
        scorer.matching_tags("Amount Due"),
        ["receipt/payable", "receipt/total"]
    );
}
