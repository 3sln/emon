# Portable experimental receipt consumer

This is the newly written experimental JSON consumer, not the private application's production parser. Its pure `.cljc` core consumes an already decoded emon model with optional financial marks. It performs receipt value parsing, conservative semantic association, and selection using logical element order; it does not repair layout or use page coordinates for ranking.

Public namespace: `receipt.experiment.marks/extract-receipt [document options]`.

```clojure
(require '[receipt.experiment.marks :as receipts])

(receipts/extract-receipt
  {:body {:kind "document"
          :children [{:id 1 :kind "paragraph" :text "Total €12.50"
                      :marks [{:tag "receipt/total" :source "financial"
                               :start 0 :length 5}]}]}}
  {:label-mode "marks"})
```

Returns prediction fields plus candidate evidence, heuristic scores, ambiguity and review diagnostics. Monetary arithmetic uses decimal strings, not floating-point values. Confidence is an application heuristic, not a calibrated probability. Financial marks label text spans; they are not typed amount/date parsers. The application supplies prototypes and similarity cutoffs separately.

Run from this directory:

```powershell
bb test
clojure -M:test
bb --classpath src bin/extract.clj annotated-model.json config/hybrid-options.json
```

The last command is a Babashka I/O wrapper; JSON decoding, encoding and file access are outside the portable core. `semantic-tags-only-options.json`, `label-text-only-options.json` and `hybrid-options.json` select marks, text or both. `financial-rules.json` is the experimental SDK label recognizer configuration, to be used by the separate annotator. The extractor does not invoke/download the embedding.

The source was exercised as Babashka, JVM Clojure and ClojureScript during the experiment. This sanitized staging copy passes 41 tests/179 assertions under Babashka; do not infer a ClojureDart compilation claim. It needs only Clojure core/string in the pure layer.

Sanitization changed the namespace and synthetic category names; all application category keyword lists were removed from public option files. Category extraction is therefore unconfigured by default. No production app parser, category asset, integration helper or app dependency is included. `SOURCE-INVENTORY.json` identifies the explicit experimental-source whitelist. Historical private production timings are opaque comparison observations, not results of this public consumer or the clean-room ML Kit reference.

The receipt policies and tag thresholds have known errors and abstentions. Changing prototypes/cutoffs can trade recall against false matches. No warranty of production parity, universal language coverage, or reproduction of the entire private historical corpus is made. No license for private application code is granted by this handoff.
