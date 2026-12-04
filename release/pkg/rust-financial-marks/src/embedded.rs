use crate::{FinancialEmbedding, PackError};

/// Load and verify the embedding bundled with the optional add-on.
pub fn load_bundled_financial_embedding() -> Result<FinancialEmbedding, PackError> {
    FinancialEmbedding::load(
        include_bytes!("../model/manifest.json"),
        include_bytes!("../model/weights.i8"),
    )
}
