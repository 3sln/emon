;; JSON decoding/encoding and filesystem I/O deliberately remain outside .cljc.
(require '[cheshire.core :as json]
         '[receipt.experiment.marks :as receipts])

(let [[model-file options-file] *command-line-args*]
  (when-not model-file
    (throw (ex-info "Usage: bb --classpath src bin/extract.clj MODEL.json [OPTIONS.json]" {})))
  (let [document (json/parse-string (slurp model-file) true)
        options (if options-file
                  (json/parse-string (slurp options-file) true)
                  {})]
    (println (json/generate-string
               (receipts/extract-receipt document options)))))
