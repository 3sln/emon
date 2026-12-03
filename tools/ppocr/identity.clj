#!/usr/bin/env bb
;; Policy identity is a hash of exact file names, NUL separators and bytes.
(require '[babashka.fs :as fs] '[clojure.string :as str] '[ppocr.pins-canon :as canon])
(import '[java.security MessageDigest])
(def names ["host/rust/src/ppocr.rs" "host/rust/src/ppocr_runtime.rs" "tools/ppocr/assets.edn"
            "host/rust/src/ppocr_image.rs" "host/rust/src/ppocr_ctc.rs" "host/rust/src/ppocr_pipeline.rs"
            "host/rust/src/ppocr_ort.c" "kin/oil.kin" "kin/oilsrc.kin" "kin/evidence.kin" "kin/ocrscript.kin" "kin/ocalib.kin" "kin/ocalibdata.kin" "kin/ocrport.kin" "kin/ocrengine.kin"
            "kin/scan.kin" "kin/pageunit.kin" "kin/seams.kin" "kin/ofuse.kin" "kin/oapp.kin" "kin/oarb.kin"])
(def host-accessors
  ";; Host adapters cannot call flat-array accessors directly: kin may inline them.\n(defn ^:pub ^I32 oe-id-len []\n  (return (oe-id-count 0)))\n\n(defn ^:pub ^I32 oe-id-value [^I32 i]\n  (return (oe-id-at 0 i)))\n")
(def h (MessageDigest/getInstance "SHA-256"))
(doseq [name names]
  (.update h (.getBytes (str name \u0000) "UTF-8"))
  (.update h (if (= name "kin/ocrengine.kin")
               (.getBytes (-> (slurp name)
                              (str/replace-first #"(:data \[)[0-9\s]+(\])" "$1MODEL_IDENTITY$2")
                              (str/replace host-accessors "")) "UTF-8")
               (if (= name "tools/ppocr/assets.edn")
                 (.getBytes (canon/canonical (slurp name)) "UTF-8") ; the ONNX Runtime pin moved to runtimes.edn (ORTPIN, D906); the identity is unchanged
                 (fs/read-all-bytes name)))))
(def identity (str "ppocr5-en-" (apply str (map #(format "%02x" (bit-and % 255)) (.digest h)))))
(def file "kin/ocrengine.kin")
(def content (slurp file))
(def want (str/join " " (map int identity)))
(def js-file "host/js/src/ppocr.js")
(def js-content (slurp js-file))
(def js-pattern #"(?<='ocr-model': ')ppocr5-en-[0-9a-f]{64}(?=')")
(assert (re-find js-pattern js-content) "could not find the JS PP-OCR policy identity")
(if (= ["--write"] *command-line-args*)
  (do (spit file (str/replace-first content #":data \[[0-9 ]+\]" (str ":data [" want "]")))
      (spit js-file (str/replace-first js-content js-pattern identity)))
  (do (assert (empty? *command-line-args*) "usage: identity.clj [--write]")
      (assert (= want (second (re-find #":data \[([0-9 ]+)\]" content)))
              "PP-OCR policy changed; regenerate identity and invalidate recordings")
      (assert (= identity (re-find js-pattern js-content))
              "JS PP-OCR policy identity is stale; regenerate identity")))
(println identity)
