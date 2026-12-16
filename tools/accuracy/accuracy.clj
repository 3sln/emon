(ns accuracy.accuracy
  "bb accuracy: score a predictor over the synthetic corpus and ratchet (D023, D077, D078).

    bb accuracy                        predictor \"emon\": the Rust Engine's driver (P1.10); the ratchet binds it (D078, D145)
                                       AND (P9.5, D494) the same documents converted by the Go host, the Java host, the C# host, the C binding and the pod (each left out
                                       LOUDLY without its toolchain) must print the Rust predictor's Model byte for byte, so they have its score (`accuracy[hosts]`)
    bb accuracy --predictor oracle     reference: gold -> Model, must score perfect
    bb accuracy --predictor degraded   fixture: damaged gold, proves the metrics move
    bb accuracy --predictor fixtures   both of the above
    bb accuracy --predictor \"CMD ...\"  any command (protocol in predict_oracle.clj)
    bb accuracy --update               record improvements and new entries in the scoreboard
    bb accuracy --only ID              score one document (no ratchet)
    bb accuracy --variants scan,pdf    score only these variants of the corpus (default: every one)
    bb accuracy --ids ID,ID            score only these documents
    bb accuracy --predictor emon-live  the Rust Engine WITH LIVE TESSERACT (P6.5, D211): the scan variants through real OCR.
                                       NOT a gate (it needs Tesseract and takes minutes); `bb ocr-live` runs it for the scans
    bb accuracy --predictor emon-live-vision  the same with Apple's Vision (`ocr-engine=apple-vision`, K8, D901) and its Tesseract fallback (P13.21b, D907): macOS only, NOT a gate (the OS build is whose engine it is)
    bb accuracy --predictor emon-live-vision-alone  Apple's Vision with no Tesseract: every page is Vision's (the reading the fallback policy starts from)
    bb accuracy --predictor emon-sealpx  the Rust Engine REPLAYING the committed transcripts of test/sealpx/replay/ovl-ID (scanned pages with seals, recorded WITH the bitmaps
                                       the page units read; P8.2, D417): `bb sealpx` runs it with `--variants scan-ovl --ids stamp-seal,seal-over-text,sig-over-name`
    bb accuracy --predictor emon-sigs  the Rust Engine REPLAYING the committed transcripts of test/signatures/replay/ID (P8.3, D433): the fixture set test/signatures (a contract
                                       with vector and raster signatures and initials, signature fields, a scan with a signature, a page with none) scored against its gold/ID.gold.json;
                                       `bb sigs` runs it
    bb accuracy --predictor emon-fusion  the Rust Engine converting BORN-DIGITAL documents with its default settings (the born-digital pages are OCR'd
                                       under `always`, P7.S), REPLAYING the committed transcripts of test/fusion/replay/ID/ (a gate's: `bb fusion`)
    bb accuracy --predictor emon-fusion-live  the same LIVE (pdfium and Tesseract). NOT a gate (needs both; takes minutes)
    bb accuracy --predictor emon-gfuse  the Rust Engine REPLAYING the committed transcripts of test/fusion/graphics/KEY (the graphics set, recorded WITH the bitmaps the tracer reads; P7.G, D512):
                                       rule and fill P/R by length and area, table-adj F1, TEDS-lite and the rule ghosts, with the evidence dump of each (`bb gfuse` runs it with `--docs`)
    bb accuracy --predictor baseline-pdfplumber|-pymupdf4llm|-docling|-tesseract   a REFERENCE (P2.10, D339): a pinned third-party
                                       extractor's adapted output (`bb baselines` makes it), scored by this scorer on a fixed subset of
                                       the input forms and recorded under `:references` by --update; never a gate, never the ratchet
    bb accuracy --predictor emon-replay  the Rust Engine REPLAYING the committed OCR transcripts of test/ocr/scan/ID/ (a gate's:
                                       `bb ocr` scores the documents that have one; no engine runs)
    bb accuracy --predictor emon-replay-vision  the same over the transcripts Apple's Vision answered, test/ocr/vision/ID/ (K8, D901; a gate's: no engine runs, on any host)
    bb accuracy --predictor emon-replay-px  the same over the WHOLE transcripts (bitmaps kept) of test/ocr/scan-px/ID/: the scans whose
                                       tables the engine reads from pixels (invoice, bank-statement: the `scan/forms` gate, D392)

RATCHET (SPEC 14.2): for every predictor that has a committed entry in
test/scoreboard.edn, every tracked metric of every category must not be worse
than committed by more than the tolerance (absolute; default 0.002, the file's
`:tolerance`). A metric that rose is reported, and `--update` writes it (the
ratchet only ever moves the recorded value toward better, never back). A metric
or category that VANISHED fails. A predictor with no committed entry is reported
\"no baseline\" and does not fail; `--update` creates it.

Scoreboard keys: predictor -> \"VARIANT/CATEGORY\" -> metric -> value. VARIANT is
the committed input form (pdf, scan, pdf-tagged); CATEGORY is the document id's
family (h, table, furn, ...) or `all`. Counts are pooled (micro-average).
No PDF tool and no producer is invoked; only committed files are read.

A PREDICTOR is a command run as  CMD ID VARIANT INPUT GOLD  that prints an emon-1
Model as JSON on stdout (exit 3: not available yet). The built-in `oracle` and
`degraded` are functions of the same shape, run in-process (their standalone
forms, predict_oracle.clj / predict_degraded.clj, print the same JSON)."
  (:require [accuracy.calib :as CAL]
            [accuracy.confrows :as CR]
            [accuracy.graphics :as G]
            [accuracy.predict-degraded :as degraded]
            [accuracy.predict-oracle :as oracle]
            [accuracy.score :as S]
            [babashka.fs :as fs]
            [babashka.process :as proc]
            [cheshire.core :as json]
            [clojure.string :as str]
            [extra-hosts :as xh]
            [pyjson])
  (:import (java.math BigDecimal RoundingMode)))

(def ROOT
  (loop [d (fs/canonicalize (System/getProperty "user.dir"))]
    (cond (nil? d) (System/getProperty "user.dir")
          (fs/exists? (fs/path d "bb.edn")) (str d)
          :else (recur (fs/parent d)))))
(def HERE (str (fs/path ROOT "tools" "accuracy")))
(def CORPUS (str (fs/path ROOT "test" "corpus" "synth")))
(def BOARD (or (System/getenv "EMON_SCOREBOARD") (str (fs/path ROOT "test" "scoreboard.edn"))))   ; the override is for tests

(def TOLERANCE 0.002)
(def UNAVAILABLE 3)
(def PREDICTORS
  {"oracle" oracle/predict
   "degraded" degraded/predict
   "emon" ["sh" (str (fs/path HERE "predict-emon.sh"))]
   "emon-live" ["sh" (str (fs/path HERE "predict-emon-live.sh"))]
   "emon-live-vision" ["sh" (str (fs/path HERE "predict-emon-live-vision.sh"))]
   "emon-live-vision-alone" ["sh" (str (fs/path HERE "predict-emon-live-vision-alone.sh"))]
   "emon-replay" ["sh" (str (fs/path HERE "predict-emon-replay.sh"))]
   "emon-sealpx" ["sh" (str (fs/path HERE "predict-emon-sealpx.sh"))]
   "emon-sigs" ["sh" (str (fs/path HERE "predict-emon-sigs.sh"))]
   "emon-replay-px" ["sh" (str (fs/path HERE "predict-emon-replay.sh")) "px"]
   "emon-replay-vision" ["sh" (str (fs/path HERE "predict-emon-replay.sh")) "vision"]
   "emon-fusion" ["sh" (str (fs/path HERE "predict-emon-fusion.sh"))]
   "emon-fusion-live" ["sh" (str (fs/path HERE "predict-emon-fusion-live.sh"))]
   "emon-gfuse" ["sh" (str (fs/path HERE "predict-emon-gfuse.sh"))]
   "emon-figures" ["sh" (str (fs/path HERE "predict-emon.sh"))]
   "baseline-pdfplumber" ["sh" (str (fs/path HERE "predict-baseline.sh")) "pdfplumber"]
   "baseline-pymupdf4llm" ["sh" (str (fs/path HERE "predict-baseline.sh")) "pymupdf4llm"]
   "baseline-docling" ["sh" (str (fs/path HERE "predict-baseline.sh")) "docling"]
   "baseline-tesseract" ["sh" (str (fs/path HERE "predict-baseline.sh")) "tesseract"]})

;; REFERENCE predictors (P2.10, D339): pinned third-party extractors, scored by this same scorer and recorded
;; under the scoreboard's `:references`, never under `:predictors`. A reference is a measurement of a pinned
;; tool, not a gate: nothing compares it with a committed value, it can fail no run, and it never feeds the
;; ratchet. It is scored on a fixed subset of the corpus's input forms (the born-digital ones for a tool that
;; reads a text layer, the scans for the OCR one); `--variants` overrides, and then it is not recorded.
;; A FIXTURE SET (P8.4): a predictor scored over hand-made fixtures that are not the synthetic corpus, in `DIR/gold/ID.gold.json`
;; beside `DIR/ID.pdf` (one input form, `pdf`), with an entry of its own: no pool of the corpus moves for it. The Rust driver is
;; the predictor, as for `emon`.
(def FIXTURE-SETS {"emon-figures" "test/assets/fig" "emon-sigs" "test/signatures"})

(def REFERENCES
  {"baseline-pdfplumber" {:tool "pdfplumber" :variants #{"pdf" "pdf-tagged"}}
   "baseline-pymupdf4llm" {:tool "pymupdf4llm" :variants #{"pdf" "pdf-tagged"}}
   "baseline-docling" {:tool "docling" :variants #{"pdf" "pdf-tagged"}}
   "baseline-tesseract" {:tool "tesseract" :variants #{"scan"}}})

(defn baseline-meta
  "What baselines.py recorded about the run that produced a reference's outputs, or {}."
  [tool]
  (let [f (str (fs/path ROOT ".cache" "baselines" tool "META.json"))]
    (if (fs/exists? f) (pyjson/parse-file f) {})))
(def FAMILY {"h" "headings" "table" "tables" "furn" "furniture" "figures" "figures"
             "lists" "lists" "script" "scripts" "columns" "columns" "footnotes" "footnotes"
             "stamp" "seals" "watermark" "watermarks" "invoice" "forms" "bank" "forms"
             "initial" "initials" "align" "align"
             ;; the fusion corpus (P6.6, D209)
             "wm" "watermarks" "bg" "watermarks" "seal" "seals" "sig" "seals"
             "outlined" "headings" "tl" "textlayer" "hidden" "textlayer"
             ;; the graphics corpus (P6.8, D227)
             "gfx" "graphics" "mixed" "graphics" "ttab" "graphics"
             ;; the figures fixtures (P8.4)
             "receipt" "receipts" "fig" "figures"
             ;; the definition lists (D998)
             "deflist" "deflists"})

;; P12.10: these new reconstruction fixtures have their own cohort. All remain
;; in the global structural pool; historical calibration populations stay fixed.
(def TABLE-MODEL-FIXTURES
  #{"table-ledger-sparse" "table-summary-and-ledger" "table-ledger-two-currency"})

(defn category [doc-id]
  (if (contains? TABLE-MODEL-FIXTURES doc-id)
    "table-model"
    (get FAMILY (first (str/split doc-id #"-" 2)) "other")))

;; --------------------------------------------------------- python number text ----

(defn pystr
  "str() of a number as Python prints it."
  [v] (if (float? v) (pyjson/float-repr v) (str v)))

(defn round6
  "Python's round(v, 6) of a float: half-even on the exact binary value."
  [v]
  (.doubleValue (.setScale (BigDecimal. (double v)) 6 RoundingMode/HALF_EVEN)))

(defn fmt-f
  "C's %.Nf of a double (round-half-even on the exact binary value)."
  [v n]
  (.toPlainString (.setScale (BigDecimal. (double v)) (int n) RoundingMode/HALF_EVEN)))

(defn fmt-g
  "C's %.<prec>g of a double."
  [v prec]
  (if (zero? v)
    "0"
    (let [bd (BigDecimal. (double v))
          r (.round bd (java.math.MathContext. (int prec) RoundingMode/HALF_EVEN))
          x (- (.precision r) (.scale r) 1)]      ; decimal exponent of the rounded value
      (if (and (>= x -4) (< x prec))
        (let [s (.toPlainString (.setScale r (max 0 (- (dec prec) x)) RoundingMode/HALF_EVEN))]
          (if (str/includes? s ".") (str/replace (str/replace s #"0+$" "") #"\.$" "") s))
        (let [digits (str (.abs (.unscaledValue r)))
              digits (str/replace digits #"0+$" "")
              digits (if (empty? digits) "0" digits)]
          (str (when (neg? v) "-") (first digits)
               (when (> (count digits) 1) (str "." (subs digits 1)))
               "e" (if (neg? x) "-" "+") (format "%02d" (Math/abs x))))))))

;; ------------------------------------------------------------------ EDN ----
;; Just enough EDN for the scoreboard: maps, keyword/string keys, numbers, strings.

(defn- sort-key [k] [(not (str/starts-with? k ":")) k])

(defn edn-write
  ([v] (edn-write v 0))
  ([v ind]
   (let [pad (apply str (repeat ind "  "))]
     (cond
       (map? v)
       (if (empty? v)
         "{}"
         (str "{\n"
              (str/join "\n"
                        (for [k (sort-by sort-key (keys v))]
                          (str pad "  " (if (str/starts-with? k ":") k (pyjson/dumps k {:ascii true}))
                               " " (edn-write (get v k) (inc ind)))))
              "}"))
       (float? v) (pyjson/float-repr (round6 v))
       :else (pyjson/dumps v {:ascii true})))))

(defn edn-read [text]
  (let [toks (vec (remove #(str/starts-with? % ";")
                          (re-seq #"\"(?:[^\"\\]|\\.)*\"|;[^\n]*|[{}]|[^\s{}]+" text)))
        pos (volatile! 0)
        val (fn val []
              (let [t (toks @pos)]
                (vswap! pos inc)
                (cond
                  (= t "{") (loop [kvs []]
                              (if (= (toks @pos) "}")
                                (do (vswap! pos inc) (apply array-map kvs))
                                (let [k (val) v (val)] (recur (conj kvs k v)))))
                  (str/starts-with? t "\"") (pyjson/parse t)
                  (str/starts-with? t ":") t
                  (= t "nil") nil
                  (re-find #"[.eE]" t) (Double/parseDouble t)
                  :else (Long/parseLong t))))]
    (val)))

(def HEADER
  ";; The accuracy scoreboard (D023, D077, SPEC 14.2).  `bb accuracy` compares a run
;; with this and FAILS on a regression beyond :tolerance; `bb accuracy --update`
;; records improvements and new entries (the ratchet only moves toward better).
;; predictor -> \"VARIANT/CATEGORY\" -> metric -> value.  Edit by running, not by hand.
;; `oracle` and `degraded` are fixtures that prove the scorer; `emon` is the real pipeline (the Rust
;; Engine, P1.10): its first run is the baseline (D145) and `bb gates` runs the ratchet.
;; `:references` (P2.10, D339) are the field's numbers: pinned third-party extractors scored by this same
;; scorer (`bb baselines`). Reference lines, not gates: nothing compares them with a run, the ratchet never
;; reads them, and `bb accuracy --update` of another predictor leaves them as they are.
")

(defn load-board []
  (if-not (fs/exists? BOARD)
    {":format" 1 ":tolerance" TOLERANCE ":predictors" {}}
    (edn-read (slurp BOARD :encoding "UTF-8"))))

(defn save-board [b]
  (spit BOARD (str HEADER (edn-write b) "\n") :encoding "UTF-8"))

;; ------------------------------------------------------------------ run ----

(def RAW (atom {}))   ; [variant doc-id] -> {:in input :out the Rust predictor's JSON, byte for byte}: what the other hosts are held to (P9.5, D494)

(defn run-predictor
  "-> [model why]; model is nil when the predictor is not available yet."
  [cmd doc-id variant inp gold-path]
  (if (fn? cmd)
    [(cmd doc-id variant inp gold-path) ""]
    (let [r (apply proc/sh (concat cmd [doc-id variant inp gold-path]))]
      (cond
        (= (:exit r) UNAVAILABLE) [nil (str/trim (:err r))]
        (not= (:exit r) 0) (do (println (format "FAIL predictor exited %d on %s/%s: %s" (:exit r) variant doc-id (str/trim (:err r))))
                               (System/exit 1))
        :else (do (when (= cmd (PREDICTORS "emon")) (swap! RAW assoc [variant doc-id] {:in inp :out (:out r)}))
                  [(pyjson/parse (:out r)) ""])))))

(def ^:dynamic *variants* nil)   ; a set of variant names, or nil for every one
(def ^:dynamic *ids* nil)        ; a set of document ids, or nil for every one
(def ^:dynamic *docs* nil)       ; a set of "VARIANT/ID" pairs, or nil: only these documents (D459: a variant's documents of a few ids)
(def ^:dynamic *rebaseline-conf* false) ; --rebaseline-conf: replace the calibration rows that read worse than the entry (D398, D488); nothing else
(def ^:dynamic *fixture-set* nil) ; a directory of FIXTURE-SETS, or nil for the synthetic corpus
(def VARIANTS ["pdf" "scan" "pdf-tagged" "scan-color" "scan-ovl"])

(defn corpus-synth []
  (let [man (pyjson/parse-file (str (fs/path CORPUS "MANIFEST.json")))]
    (for [doc-id (sort (keys (get man "docs")))
          :when (or (nil? *ids*) (contains? *ids* doc-id))
          :let [files (get-in man ["docs" doc-id "files"])]
          variant VARIANTS
          :when (or (nil? *variants*) (contains? *variants* variant))
          :when (or (nil? *docs*) (contains? *docs* (str variant "/" doc-id)))
          :when (contains? files variant)]
      [doc-id variant (str (fs/path CORPUS (get-in files [variant "path"])))
       ;; the overlay scans have their own gold: the document's, plus the overlays' ledger and seal nodes (D209)
       (str (fs/path CORPUS (if (= variant "scan-ovl") "gold-ovl" "gold")
                     (str doc-id (if (= variant "scan-ovl") ".ovl" "") ".gold.json")))])))

(defn corpus []
  (if *fixture-set*
    (for [g (sort (map str (fs/glob (str (fs/path ROOT *fixture-set* "gold")) "*.gold.json")))
          :let [doc-id (str/replace (str (fs/file-name g)) #"\.gold\.json$" "")]
          :when (or (nil? *ids*) (contains? *ids* doc-id))
          :when (or (nil? *variants*) (contains? *variants* "pdf"))]
      [doc-id "pdf" (str (fs/path ROOT *fixture-set* (str doc-id ".pdf"))) g])
    (corpus-synth)))

(def MANIFEST (delay (pyjson/parse-file (str (fs/path CORPUS "MANIFEST.json")))))

(defn doc-graphics
  "What the graphics metrics need of a document besides its prediction (P6.8): the rule truth (rules.json, or nil) and the
  MANIFEST facts."
  [doc-id]
  (let [f (fs/path CORPUS "gold" (str doc-id ".rules.json"))]
    {:rules (when (fs/exists? f) (pyjson/parse-file (str f)))
     :facts (get-in @MANIFEST ["docs" doc-id "facts"])}))

(defn dump-of
  "The evidence dump of a prediction for the graphics metrics, or :none: the oracle writes the one a perfect emon would; `emon`
  runs the driver with --out=evidence on the documents that have graphics truth; every other predictor has none."
  [cmd doc-id variant inp gold-path {:keys [rules facts]}]
  (cond
    (= cmd (PREDICTORS "oracle")) (G/oracle-dump rules facts variant)
    (and (contains? #{(PREDICTORS "emon") (PREDICTORS "emon-gfuse")} cmd) (or rules (get facts "tag-verdict")))
    (let [r (apply proc/sh (concat ["env" "EMON_OUT=evidence"] cmd [doc-id variant inp gold-path]))]
      (if (zero? (:exit r)) (json/parse-string (:out r)) :none))
    :else :none))

(defn evaluate
  "-> [board entry {\"variant/cat\" {\":metric\" v}}, per-document metrics] or [nil why] if unavailable."
  ([cmd] (evaluate cmd nil))
  ([cmd only]
   ;; each document is scored independently: predict in order (a predictor may say
   ;; "unavailable" on the first), score in parallel
   (let [docs (filter (fn [[doc-id]] (or (nil? only) (= doc-id only))) (corpus))
         preds (loop [ds (seq docs), out []]
                 (if-let [[[doc-id variant inp gp] & more] ds]
                   (let [[pred why] (run-predictor cmd doc-id variant inp gp)
                         g (doc-graphics doc-id)]
                     (if (nil? pred)
                       [nil why]
                       (recur more (conj out [pred (assoc g :variant variant :dump (dump-of cmd doc-id variant inp gp g))]))))
                   [out nil]))]
     (if (nil? (first preds))
       [nil (second preds)]
       (loop [rs (pmap (fn [[doc-id variant _ gp] pred]
                         (let [gold (pyjson/parse-file gp)]
                           [doc-id variant (merge (get (S/score (first pred) gold (second pred)) "counts")
                                                  ;; the calibration counts (P10.1): a Model with no conf has none
                                                  (CR/counts (first pred) gold))]))
                       docs (first preds))
              pools {}, per-doc (array-map)]
         (if-let [[[doc-id variant c] & more] (seq rs)]
           (recur more
                  (reduce (fn [p cat]
                            (let [counts (if (and (= cat "all") (contains? TABLE-MODEL-FIXTURES doc-id))
                                           (into {} (remove (fn [[k _]] (str/starts-with? k "conf.")) c))
                                           c)]
                              (update p (str variant "/" cat) (fnil conj []) counts)))
                          ;; New receipt truth is its own ratcheted population. Keep the
                          ;; historical all population fixed rather than weakening its baseline.
                          pools (if (str/starts-with? doc-id "receipt-")
                                  [(category doc-id)] ["all" (category doc-id)]))
                  (assoc per-doc (str variant "/" doc-id) (merge (S/metrics c) (CAL/metrics c))))
       [(apply array-map
               (mapcat (fn [[k cs]]
                         [k (apply array-map
                                   (mapcat (fn [[m v]] [(str ":" m) (round6 v)])
                                           (let [pc (S/pool cs)] (merge (S/metrics pc) (CAL/metrics pc)))))])
                       (sort-by key pools)))
        per-doc]))))))

(defn lower-better? [metric]
  (or (contains? S/LOWER-IS-BETTER (str/replace metric #"^:+" ""))
      (CAL/lower-better? metric)))

(defn compare-boards
  "-> [regressions improvements vanished] as vectors of [key metric old new]."
  [old new tol]
  (reduce
   (fn [[reg imp gone] [key ms]]
     (reduce
      (fn [[reg imp gone] [m ov]]
        (let [nv (get-in new [key m])]
          (if (nil? nv)
            [reg imp (conj gone [key m ov nil])]
            (let [d (if (lower-better? m) (- ov nv) (- nv ov))]
              (cond (< d (- tol)) [(conj reg [key m ov nv]) imp gone]
                    (> d 1e-7) [reg (conj imp [key m ov nv]) gone]
                    :else [reg imp gone])))))
      [reg imp gone] ms))
   [[] [] []] old))

(defn show
  ([title rows] (show title rows 25))
  ([title rows limit]
   (when (seq rows)
     (println (format "  %s: (%d)" title (count rows)))
     (doseq [[key m ov nv] (take limit rows)]
       (println (format "    %-22s %-24s %s -> %s" key m (pystr ov) (if (nil? nv) "absent" (fmt-g nv 6)))))
     (when (> (count rows) limit)
       (println (format "    ... %d more" (- (count rows) limit)))))))

(defn merge-up
  "The ratchet: per metric keep the better value; add what is new."
  [old new]
  (reduce (fn [out [key ms]]
            (reduce (fn [out [m nv]]
                      (let [ov (get-in out [key m])]
                        (if (or (nil? ov) (if (lower-better? m) (< nv ov) (> nv ov)))
                          (assoc-in out [key m] nv)
                          out)))
                    (if (contains? out key) out (assoc out key (array-map)))
                    ms))
          old new))

(defn do-predictor [name cmd board update only]
  (let [[entry extra] (evaluate cmd only)]
    (cond
      (nil? entry)
      (do (println (format "  ok   accuracy[%s]: not yet available (%s); nothing scored, not a failure" name extra))
          [0 board])

      only
      (do (doseq [[k ms] extra]
            (println (str "  " k))
            (doseq [[m v] (sort-by key ms)]
              (println (format "    %-24s %s" m (fmt-f v 4)))))
          [0 board])

      (contains? REFERENCES name)
      ;; a reference line: reported, and with --update REPLACED (a measurement of a pinned tool, not a
      ;; ratchet), under :references; it compares with nothing and fails nothing
      (let [n (reduce + (map count (vals entry)))
            ref (REFERENCES name)
            meta (baseline-meta (:tool ref))
            docs (frequencies (map second (corpus)))
            variants (str/join "," (sort (keys docs)))]
        (println (format "  ok   accuracy[%s]: REFERENCE, %d metrics in %d categories over %s (%s documents); not a gate%s"
                         name n (count entry) variants
                         (str/join "+" (map #(get docs %) (sort (keys docs))))
                         (if update "" " (run --update to record)")))
        (if (and update (= *variants* (:variants ref)) (nil? *ids*))
          (let [rec (array-map ":tool" (:tool ref)
                               ":version" (get meta "version" "unknown")
                               ":pins" (get meta "pins" "")
                               ":variants" variants
                               ":documents" (apply array-map (mapcat (fn [[k v]] [k v]) (sort-by key docs)))
                               ":scores" entry)
                board (assoc-in board [":references" name] rec)]
            (save-board board)
            (println (format "  ok   reference recorded: %s :references %s" (str (fs/relativize ROOT BOARD)) name))
            [0 board])
          [0 board]))

      (and *rebaseline-conf* (get-in board [":predictors" name]))
      ;; D398 / D488: a refit changes what a confidence means, so the calibration rows (`conf-ece-*`, `conf-brier-*`) that now
      ;; read worse than the entry beyond :tolerance are REPLACED by the measured value. Nothing else moves: not an
      ;; improvement, not a conf row inside the tolerance, not another metric (a regression of one of those still fails).
      (let [tol (get board ":tolerance" TOLERANCE)
            old (get-in board [":predictors" name])
            [reg _ gone] (compare-boards old entry tol)
            conf? (fn [[_ m]] (CAL/lower-better? m))
            conf-reg (filter conf? reg)
            other-reg (remove conf? reg)
            fails (if (or (seq other-reg) (seq gone)) 1 0)]
        (show "regressions that are not calibration rows" other-reg)
        (show "vanished" gone)
        (show "calibration rows re-baselined" conf-reg 1000)
        (if (pos? fails)
          (do (println (format "  FAIL accuracy[%s]: %d regression(s) that are not calibration rows, %d vanished; nothing written"
                               name (count other-reg) (count gone)))
              [fails board])
          (let [board (reduce (fn [b [key m _ nv]] (assoc-in b [":predictors" name key m] nv)) board conf-reg)]
            (when (seq conf-reg) (save-board board))
            (println (format "  ok   accuracy[%s]: %d calibration row(s) re-baselined" name (count conf-reg)))
            [0 board])))

      :else
      (let [tol (get board ":tolerance" TOLERANCE)
            old (get-in board [":predictors" name])
            n (reduce + (map count (vals entry)))
            fails 0
            fails (if (= name "oracle")
                    (let [bad (vec (for [[k ms] entry [m v] ms
                                         :when (and (> (Math/abs (- v (if (lower-better? m) 0.0 1.0))) 1e-9)
                                                    (not (str/starts-with? m ":order")))]
                                     [k m 1.0 v]))]
                      (if (seq bad)
                        (do (println "  FAIL accuracy[oracle] is not perfect, so the SCORER is wrong:")
                            (show "imperfect" bad)
                            (inc fails))
                        fails))
                    fails)
            fails (if (nil? old)
                    (do (println (format "  ok   accuracy[%s]: %d metrics in %d categories, no committed baseline%s"
                                         name n (count entry) (if update "" " (run --update to record)")))
                        fails)
                    (let [[reg imp gone] (compare-boards old entry tol)]
                      (show (format "regressions beyond %s" (fmt-g tol 4)) reg)
                      (show "vanished" gone)
                      (show "improved (--update records)" imp)
                      (if (or (seq reg) (seq gone))
                        (do (println (format "  FAIL accuracy[%s]: %d regression(s), %d vanished metric(s)" name (count reg) (count gone)))
                            (inc fails))
                        (do (println (format "  ok   accuracy[%s]: %d metrics, none regressed beyond %s (%d improved)"
                                             name n (fmt-g tol 4) (count imp)))
                            fails))))]
        (if (and update (zero? fails))
          (let [board (-> board
                          (assoc-in [":predictors" name] (merge-up (or old (array-map)) entry))
                          (assoc ":tolerance" tol))]
            (save-board board)
            (println (format "  ok   scoreboard updated: %s" (str (fs/relativize ROOT BOARD))))
            [fails board])
          [fails board])))))

(defn cross-hosts
  "P9.5 (D494): the scorer reads the Model, so every host that gives the Rust predictor's JSON byte for byte over the same documents gets its score. The Go
  host, the Java host, the C# host, the C binding and the pod (each LEFT OUT LOUDLY without its toolchain) convert every document the run scored, and each
  must print the Model the Rust Engine did; two workers at a time. -> the number of differing documents."
  []
  (let [raw @RAW
        extras (xh/engines {:hosts [:go :java :csharp :c :pod]
                            :on-fail (fn [& m] (println "  FAIL" (apply str m)) (System/exit 1))})
        docs (vec (sort-by (comp str key) raw))
        t0 (System/currentTimeMillis)
        diffs (atom [])
        work (fn [part]
               (doseq [[[variant doc-id] {:keys [in out]}] part
                       {:keys [label drv]} extras]
                 (let [r (xh/run drv [in])]
                   (when-not (and (zero? (:exit r)) (= out (:out r)))
                     (swap! diffs conj (format "%s/%s: the %s host gives %s" variant doc-id label
                                               (if (zero? (:exit r)) "another Model than Rust's" (str "exit " (:exit r) ": " (str/trim (:err r))))))))))
        halves (partition-all (max 1 (quot (inc (count docs)) 2)) docs)]
    (when (and (seq extras) (seq docs))
      (run! deref (doall (map #(future (work %)) halves)))
      (doseq [d (take 20 @diffs)] (println "  FAIL accuracy cross-host:" d))
      (when (empty? @diffs)
        (println (format "  ok   accuracy[hosts]: %d documents converted by %s: the Rust predictor's Model, byte for byte, so the same score (%d s)"
                         (count docs) (xh/names extras) (quot (- (System/currentTimeMillis) t0) 1000)))))
    (count @diffs)))

(defn -main [& argv]
  (loop [a argv, pred "emon", update false, only nil]
    (if (seq a)
      (let [x (first a)]
        (case x
          "--predictor" (recur (nnext a) (second a) update only)
          "--update" (recur (next a) pred true only)
          ;; P11.7, D528: the ratchet is the whole scoreboard entry (a subset of documents would move its means), so --fast changes only the cross-host check: Go, not Java/C#/C/pod
          "--fast" (recur (next a) pred update only)
          "--only" (recur (nnext a) pred update (second a))
          "--rebaseline-conf" (do (alter-var-root #'*rebaseline-conf* (constantly true))
                                  (recur (next a) pred update only))
          "--variants" (do (alter-var-root #'*variants* (constantly (set (str/split (second a) #","))))
                           (recur (nnext a) pred update only))
          "--ids" (do (alter-var-root #'*ids* (constantly (set (str/split (second a) #","))))
                      (recur (nnext a) pred update only))
          "--docs" (do (alter-var-root #'*docs* (constantly (set (str/split (second a) #","))))
                       (recur (nnext a) pred update only))
          (do (println "usage: accuracy.clj [--predictor emon|emon-live|emon-replay|oracle|degraded|fixtures|CMD] [--update | --rebaseline-conf] [--only ID] [--variants V,V] [--ids ID,ID] [--docs V/ID,V/ID]")
              (System/exit 2))))
      (let [_ (xh/fast-note "accuracy" "the Rust predictor's whole ratchet (every document); the cross-host check runs the Go host only, not Java, C#, C or the pod")
            board (load-board)
            ;; a reference is scored on its fixed subset of the input forms unless --variants says otherwise
            _ (when (contains? FIXTURE-SETS pred)
                (alter-var-root #'*fixture-set* (constantly (FIXTURE-SETS pred))))
            _ (when (and (contains? REFERENCES pred) (nil? *variants*))
                (alter-var-root #'*variants* (constantly (:variants (REFERENCES pred)))))
            runs(cond (= pred "fixtures") [["oracle" (PREDICTORS "oracle")] ["degraded" (PREDICTORS "degraded")]]
                       (contains? PREDICTORS pred) [[pred (PREDICTORS pred)]]
                       :else (let [cmd (str/split (str/trim pred) #"\s+")] [[(first cmd) cmd]]))
            [fails _] (reduce (fn [[fails board] [name cmd]]
                                (let [[f board] (do-predictor name cmd board update only)]
                                  [(+ fails f) board]))
                              [0 board] runs)
            ;; the other hosts, over the documents the Rust predictor scored (only the plain `emon` predictor, whole: not --only, not --update)
            fails (if (and (zero? fails) (= pred "emon") (nil? only) (not update) (seq @RAW))
                    (+ fails (cross-hosts))
                    fails)]
        (System/exit (if (pos? fails) 1 0))))))

(when (= *file* (System/getProperty "babashka.file"))
  (apply -main *command-line-args*))
