#!/usr/bin/env bb
;; Korean control (D936): the korean-kogl-tables corpus shard (29 pages of table text, 14 scored: see test/ocr/korean-pages.edn; KOGL Type 1, ground truth from the HWPX grids) under each available OCR engine.
;; NOT a gate: live, macOS (Apple Vision), needs the corpus shard, the pinned tessdata (`bb tessdata-fetch --langs kor,eng,osd`) and the drivers of tools/controls/controls.clj.
;;
;;     bb tools/ocr/korean.clj [--engines tess-eng,tess-kor,vision,turnkey] [--limit N] [--check | --update] [--out FILE]
;;
;; Per engine, micro-averaged over the pages: CER (default: order-free, (max(len) - characters in common) / gold length, whitespace removed, for table pages whose reading order is the engine's own; --ordered: the edit distance, slow),
;; Hangul recall and precision (character multisets: order-free), word recall and precision (whitespace tokens as multisets; Korean IS spaced, so a word is a token),
;; and the pages with no Hangul at all. --check compares with test/ocr/korean-baseline.edn (a ratchet: a CER above baseline + tolerance, or a recall below it, fails);
;; --update records improvements only. Needs `.cache/emon-rs-fusion` (Tesseract) and `.cache/emon-rs-vision-tess` (Vision, with Tesseract as the fallback) as controls.clj builds them.
(require '[babashka.fs :as fs] '[babashka.process :as p] '[cheshire.core :as json] '[clojure.string :as str] '[clojure.edn :as edn] '[clojure.pprint :as pp])

(def root (str (fs/canonicalize ".")))
(def args (vec *command-line-args*))
(defn opt [f d] (or (second (drop-while #(not= f %) args)) d))
(def scratch (or (System/getenv "EMON_SCRATCH") (str root "/.cache/scratch")))
(def shard (opt "--shard" (str root "/corpus/multilingual/korean-kogl-tables")))
(def tessdata (opt "--tessdata" (str root "/.cache/tessdata")))
(def baseline-file (str root "/test/ocr/korean-baseline.edn"))
(def engine-names (str/split (opt "--engines" "tess-eng,tess-kor,vision,turnkey") #","))
(def limit (parse-long (opt "--limit" "1000")))
(def tol 0.005)
(def ordered? (boolean (some #{"--ordered"} args))) ; the edit distance is slow in babashka: the default CER is the order-free character-bag error
(def fusion (opt "--tesseract-bin" (str root "/.cache/emon-rs-fusion/target/release/emon-rs")))
(def vision (opt "--vision-bin" (str root "/.cache/emon-rs-vision-tess/target/release/emon-rs")))
(def engines
  {"tess-eng" {:bin fusion :flags ["--pdfium" (str "--tesseract=" tessdata)]}
   "tess-kor" {:bin fusion :flags ["--pdfium" (str "--tessdata=" tessdata) "--lang=kor"]}
   "vision" {:bin vision :flags ["--pdfium" "--ocr-engine=apple-vision"]}
   "turnkey" {:bin vision :flags ["--pdfium" "--ocr-engine=apple-vision" (str "--tesseract=" tessdata)]}})

(defn node-text [n] (if (some? (:text n)) (:text n) (str/join " " (map node-text (:children n)))))
(defn nfkc [s] (str s)) ; babashka has no java.text.Normalizer: gold and reading go through the same function; the Model's Hangul is composed (NFC)
(defn squash [s] (str/replace (nfkc s) #"\s+" ""))
(defn hangul? [c] (let [i (int c)] (or (<= 0xAC00 i 0xD7A3) (<= 0x1100 i 0x11FF) (<= 0x3130 i 0x318F))))
(defn words [s] (remove str/blank? (str/split (nfkc s) #"\s+")))

(defn lev-band
  "Edit distance if it is at most k, else nil (Ukkonen's band: O(n k))."
  [^String a ^String b k]
  (let [n (count b) m (count a) inf (+ n m 10)]
    (when (<= (Math/abs (- n m)) k)
      (let [w (inc (* 2 k))]
        ;; row i holds columns j = i-k .. i+k at index j-i+k
        (loop [i 0 ^longs prev (long-array (map (fn [x] (let [j (- x k)] (if (<= 0 j n) j inf))) (range w)))]
          (if (= i m)
            (let [d (aget prev (+ (- n m) k))] (when (<= d k) d))
            (let [i1 (inc i) ^longs cur (long-array w)]
              (loop [x 0]
                (when (< x w)
                  (let [j (+ (- x k) i1)]
                    (aset cur x
                          (long (if (or (< j 0) (> j n)) inf
                                    (if (zero? j) i1
                                        (min (if (< (inc x) w) (inc (aget prev (inc x))) inf) ; deletion of a[i]  (prev row, same j)
                                             (if (> x 0) (inc (aget cur (dec x))) inf)          ; insertion of b[j-1]
                                             (+ (aget prev x) (if (= (.charAt a i) (.charAt b (dec j))) 0 1))))))))
                  (recur (inc x))))
              (recur i1 cur))))))))

(defn lev [a b]
  (let [lo (Math/abs (- (count a) (count b)))]
    (loop [k (max 32 lo)]
      (or (lev-band a b k) (recur (* 2 k))))))

(defn overlap [fa fb] (reduce + (map (fn [[k v]] (min v (get fb k 0))) fa)))

(declare run-page*)
(defn run-page [engine pdf]
  (let [cache (str scratch "/korean-" engine "-" (fs/file-name pdf) ".txt")]
    (if (fs/exists? cache) (slurp cache)
        (let [t (run-page* engine pdf)] (when t (spit cache t)) t))))
(defn run-page* [engine pdf]
  (let [{:keys [bin flags]} (engines engine)
        r (apply p/shell {:out :string :err :string :continue true :timeout 600000
                          :extra-env {"TESSDATA_PREFIX" tessdata}}
                 bin (concat flags ["--ocr=auto" "--out=json" pdf]))]
    (when (zero? (:exit r))
      (let [m (json/parse-string (:out r) true)]
        (str/join " " (map node-text (cons (:body m) (:furniture m))))))))

(def all-pages? (boolean (some #{"--all"} args))) ; every page of the shard, not only those whose truth is the page (test/ocr/korean-pages.edn)
(def scored-ids (set (edn/read-string (slurp (str root "/test/ocr/korean-pages.edn")))))
(def pages (->> (edn/read-string (slurp (str root "/test/corpus/korean-kogl-tables.edn")))
                :pages (filter #(or all-pages? (scored-ids (:id %)))) (map #(assoc % :image (str "images/" (:id %) ".png") :gold (str "gold/" (:id %) ".txt")))
                (take limit) vec))
(fs/create-dirs (str scratch "/kpdf"))
(defn pdf-of [{:keys [id image]}]
  (let [pdf (str scratch "/kpdf/" id ".pdf")]
    (when-not (fs/exists? pdf)
      (p/shell "magick" (str shard "/" image) "-units" "PixelsPerInch" "-density" "200" pdf))
    pdf))

(defn score [engine]
  (let [rows (for [pg pages]
               (let [gold (slurp (str shard "/" (:gold pg)))
                     out (or (run-page engine (pdf-of pg)) "")
                     g (squash gold) o (squash out)
                     gh (frequencies (filter hangul? g)) oh (frequencies (filter hangul? o))
                     gw (frequencies (words gold)) ow (frequencies (words out))]
                 {:id (:id pg) :ed (if ordered? (lev g o) (- (max (count g) (count o)) (overlap (frequencies g) (frequencies o)))) :glen (count g) :gh (reduce + (vals gh)) :oh (reduce + (vals oh)) :hok (overlap gh oh)
                  :gw (reduce + (vals gw)) :ow (reduce + (vals ow)) :wok (overlap gw ow) :nohangul (zero? (reduce + (vals oh)))}))
        sum (fn [k] (reduce + (map k rows)))
        r4 (fn [x] (/ (Math/round (* 10000.0 x)) 10000.0))]
    {:engine engine :pages (count rows)
     :cer (r4 (/ (sum :ed) (max 1 (sum :glen))))
     :hangul-recall (r4 (/ (sum :hok) (max 1 (sum :gh)))) :hangul-precision (r4 (/ (sum :hok) (max 1 (sum :oh))))
     :word-recall (r4 (/ (sum :wok) (max 1 (sum :gw)))) :word-precision (r4 (/ (sum :wok) (max 1 (sum :ow))))
     :no-hangul-pages (count (filter :nohangul rows))}))

(def results (mapv score engine-names))
(doseq [r results] (prn r))
(when-let [o (some-> (opt "--out" nil))] (spit o (with-out-str (pp/pprint results))))
(let [base (when (fs/exists? baseline-file) (edn/read-string (slurp baseline-file)))
      by (into {} (map (juxt :engine identity)) base)]
  (cond
    (some #{"--check"} args)
    (let [bad (for [r results :let [b (by (:engine r))] :when b
                    k [:cer :hangul-recall :word-recall] 
                    :when (if (= k :cer) (> (k r) (+ (k b) tol)) (< (k r) (- (k b) tol)))]
                [(:engine r) k (k b) (k r)])]
      (if (seq bad) (do (println "  FAIL korean ratchet:" (pr-str bad)) (System/exit 1)) (println "  ok korean ratchet")))
    (some #{"--update"} args)
    (let [merged (mapv (fn [r] (let [b (by (:engine r))]
                                 (if (and b (not (< (:cer r) (:cer b)))) b r))) results)]
      (spit baseline-file (with-out-str (pp/pprint merged))) (println "  wrote" baseline-file))))
