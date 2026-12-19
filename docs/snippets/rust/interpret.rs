use emon::{Engine, Input, Options, HtmlOptions};
use emon::interpretation::Dictionary;
use emon::lexicons::{fi, sv};

fn process(engine: &Engine, bytes: Vec<u8>) -> Result<String, emon::Error> {
    let mut dictionary = Dictionary::from_shards([
        fi::generic::SHARD, fi::receipt::SHARD,
        sv::generic::SHARD, sv::receipt::SHARD,
        "011fiFI\tOma summa\n",
    ]).expect("valid application vocabulary");
    let input = Input::bytes(bytes).with_locale_guess("fi-FI");
    let reading = engine.recognize(input, &Options::default())?;
    let mut layout = reading.reconstruct()?;
    let result = layout.interpret(&mut dictionary);
    for row in result.rows() {
        println!("{} = {}", row.label, row.value);
        if row.conflict {
            for other in &row.alternatives {
                println!("  also read {} at {:?}", other.value, other.value_words);
            }
        }
    }
    let _html = result.to_html(&HtmlOptions::default());
    Ok(result.to_json())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::new(emon::Config::default());
    let json = process(&engine, std::fs::read("report.pdf")?)?;
    assert!(json.contains("\"emon-interpretation\":2"));
    Ok(())
}
