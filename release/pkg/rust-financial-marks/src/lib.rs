include!(concat!(env!("OUT_DIR"), "/marks_kin.rs"));
mod embedding;
mod embedding_recognizer;
mod error;
#[cfg(feature = "classifier-reference")]
mod model;
#[cfg(feature = "classifier-reference")]
mod pack;
mod recognize;

#[cfg(feature = "embedded-model")]
mod embedded;
#[cfg(feature = "emon-model")]
mod emon_adapter;

#[cfg(feature = "embedded-model")]
pub use embedded::load_bundled_financial_embedding;
pub use embedding::FinancialEmbedding;
pub use embedding_recognizer::{
    EmbeddingMatch, EmbeddingRule, EmbeddingTerm, FinancialEmbeddingRecognizer,
};
#[cfg(feature = "emon-model")]
pub use emon_adapter::{
    annotate_embedding_model, annotate_embedding_model_with_candidates, MarkSource,
};
#[cfg(all(feature = "emon-model", feature = "classifier-reference"))]
pub use emon_adapter::{
    annotate_model, annotate_model_with_candidates, annotate_model_with_candidates_and_source,
    annotate_model_with_source,
};
pub use error::PackError;
pub use label::{label_digest as blake2s32, normalize_label};
pub use recognize::{
    label_candidates, label_candidates_with_breaks, saved_label_candidates, FinancialMark, LabelCandidate,
};
#[cfg(feature = "classifier-reference")]
pub use {
    model::LabelModel,
    pack::{FinancialPack, TemporalHead},
    recognize::{FinancialRecognizer, MarkAliases, MarkRoleTags},
};
