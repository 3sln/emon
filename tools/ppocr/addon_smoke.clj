#!/usr/bin/env bb
;; Test the actual unpacked release payload from a fresh directory, outside the repo cwd.
(require '[archives :as archives] '[babashka.fs :as fs] '[babashka.process :refer [process]]
         '[clojure.string :as str] '[process-env :as process-env])
(let [[archive] *command-line-args*
      _ (assert (= 1 (count *command-line-args*)) "usage: addon_smoke.clj ARCHIVE")
      root (str (fs/absolutize "."))
      scratch (fs/create-temp-dir {:dir ".cache" :prefix "ppocr-addon-smoke-"})
      scratch (str (fs/absolutize scratch))
      cli-dir (str scratch "/cli") pp-dir (str scratch "/pp")
      version (:version (clojure.edn/read-string (slurp "version.edn")))
      name (str/replace (str (fs/file-name archive)) #"\.(tar\.gz|zip)$" "")
      triple (subs name (count (str "emon-ppocr-" version "-")))
      win? (str/includes? triple "windows") mac? (str/includes? triple "apple")
      cli-archive (str root "/.cache/cli/emon-" version "-" triple (if win? ".zip" ".tar.gz"))
      unpack (fn [a d] (fs/create-dirs d)
               (if win? (fs/unzip a d)
                 (archives/untar! a d)))]
  (assert (fs/regular-file? cli-archive) "build bb cli --check before the add-on smoke")
  (try
    (unpack (str (fs/absolutize archive)) pp-dir) (unpack cli-archive cli-dir)
    (let [pp (str pp-dir "/" name) cli (str cli-dir "/emon-" version "-" triple)
          lib (str pp "/lib/" (if win? "emon_ppocr_adapter.dll" (str "libemon_ppocr_adapter." (if mac? "dylib" "so"))))
          env {"EMON_CS_SHARED_COMPILATION" "false" "EMON_PPOCR_LIB" lib
               "EMON_PPOCR_MODELS" (str pp "/models") "TESSDATA_PREFIX" (str pp "/models")
               "EMON_OFFLINE" "1" "EMON_MODELS" "" "EMON_PACK_CACHE" (str scratch "/packs")
               "EMON_PDFIUM_LIB" "" "EMON_TESSDATA" ""}
          opts {:dir scratch :out :string :err :string :shutdown nil}
          exe (str cli "/bin/emon" (when win? ".exe"))
          invoke (fn [selector extra] @(process [exe "convert" selector (str root "/test/raster/receipt-photo.png")]
                                       (merge opts (process-env/options (merge env extra)))))
          mixed "--ocr-engine=ppocr"
          missing-models {"EMON_PPOCR_MODELS" (str scratch "/absent-models")}
          missing-model? #(some (fn [name] (str/includes? (:err %) name)) ["pack-missing" "ppocr-models-missing"])
          r (invoke mixed {}) expected (slurp "tools/ppocr/release-smoke.html")]
      (assert (zero? (:exit r)) (str "unpacked PP conversion failed: " (:err r)))
      (assert (= expected (:out r)) "unpacked PP result differs from committed reference")
      (let [convert (fn [flags] @(process (into [exe "convert" (str root "/samples/invoice.pdf")] flags)
                                  (merge opts (process-env/options env))))
            ordinary (convert []) experimental (convert ["--ocr-engine=ppocr"])]
        (assert (and (zero? (:exit ordinary)) (zero? (:exit experimental))) "born-digital smoke conversion failed")
        (assert (= (:out ordinary) (:out experimental)) "PP changed born-digital HTML"))
      (let [r (invoke mixed {"EMON_PPOCR_LIB" (str scratch "/absent-library")})]
        (assert (and (= 3 (:exit r)) (some #(str/includes? (:err r) %) ["adapter-runtime-missing" "ppocr-runtime-missing"]))
                (str "missing PP runtime error: " (:err r))))
      (let [r (invoke mixed missing-models)]
        (assert (and (zero? (:exit r)) (str/includes? (:out r) "Field Notes on Soil Moisture") (missing-model? r))
                (str "missing PP models should retain the Tesseract reading: " (:err r))))
      (let [r (invoke "--ocr-engines=ppocr-alone" missing-models)]
        (assert (and (= 3 (:exit r)) (empty? (:out r)) (missing-model? r))
                (str "the sole OCR reader should report missing PP models: " (:err r))))
      (println "PASS unpacked PP add-on + CLI receipt reference, born-digital equality, Tesseract fallback and missing-input errors:" triple))
    (finally (fs/delete-tree scratch))))
