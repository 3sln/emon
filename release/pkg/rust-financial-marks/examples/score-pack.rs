use std::fs;
use std::path::PathBuf;

use emon_financial_marks::FinancialPack;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("pass a shared-pack directory")?,
    );
    let manifest = fs::read(directory.join("manifest.json"))?;
    let weights = fs::read(directory.join("weights.i8"))?;
    let pack = FinancialPack::load(&manifest, &weights)?;
    println!("model={} bytes={}", pack.id, weights.len());
    for text in [
        "Amount Due",
        "Total Paid",
        "Transaction Date",
        "Fecha",
        "Transaction Time",
        "Hora",
    ] {
        let scores = pack.financial_roles.score(text).unwrap_or_default();
        println!("{text:?}: payable scores={scores:?}");
        if let Some(head) = &pack.transaction_date {
            println!(
                "  date {:.3} cutoff {:.3}",
                head.model.score(text).map_or(-1.0, |p| p[0]),
                head.min_probability
            );
        }
        if let Some(head) = &pack.transaction_time {
            println!(
                "  time {:.3} cutoff {:.3}",
                head.model.score(text).map_or(-1.0, |p| p[0]),
                head.min_probability
            );
        }
    }
    Ok(())
}
