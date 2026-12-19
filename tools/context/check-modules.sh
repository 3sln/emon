#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
kin/scripts/emon-rs-build >/dev/null
target=.cache/emon-rs/target/release
dir=$(mktemp -d)
cat > "$dir/consumer.rs" <<'RS'
use emon::{Config, Engine, Input, Options};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let input = Input::bytes(std::fs::read(path).unwrap());
    #[allow(unused_mut)]
    let mut reading = Engine::new(Config::default()).recognize(input, &Options::default()).unwrap();
    #[cfg(read_only)]
    print!("{}", reading.to_json());
    #[cfg(not(read_only))]
    {
        use emon::interpretation::Dictionary;
        #[cfg(all_packs)]
        let mut dict = Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
        #[cfg(selected)]
        let mut dict = {
            use emon::lexicons::fi::{generic, receipt};
            Dictionary::from_shards([generic::SHARD, receipt::SHARD, "011fiFI\tOma summa\n"]).unwrap()
        };
        let mut layout = reading.reconstruct().unwrap();
        print!("{}", layout.interpret(&mut dict).to_json());
    }
}
RS
for arm in read_only selected all_packs; do
  rustc --edition=2021 -O --cfg "$arm" "$dir/consumer.rs" -L "dependency=$target/deps" --extern "emon=$target/libemon.rlib" -o "$dir/$arm"
  "$dir/$arm" test/corpus/synth/pdf/h-plain.pdf > "$dir/$arm.json"
  nm "$dir/$arm" > "$dir/$arm.sym"
  wc -c "$dir/$arm"
done
for symbol in si_process rd_layout en_stage3; do
  if grep -q "$symbol" "$dir/read_only.sym"; then echo "unexpected $symbol in reading SDK"; exit 1; fi
  grep -q "$symbol" "$dir/all_packs.sym" || { echo "missing control symbol $symbol"; exit 1; }
done
python3 - "$dir" <<'PY'
from pathlib import Path
import sys
root = Path(sys.argv[1])
for name in ("read_only", "selected", "all_packs"):
    data = (root/name).read_bytes()
    for prefix in (b"010fi--", b"041fi--", b"122fi--", b"010sv--", b"233en--", b"243es--", b"173fi--", b"094fi--"):
        expected = name == "all_packs" or (name == "selected" and prefix in (b"010fi--", b"041fi--"))
        assert ((prefix + b"\t") in data) == expected, (name, prefix)
PY
