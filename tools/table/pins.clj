(ns table.pins
  "Pinned table cases: documents whose tables a DEVLOG entry resolved, held to what they read now.

     bb table-pins [--driver PATH] [ID...]   check every pin (or these): exit 1 on a regression
     bb table-pins --write [ID...]           re-pin from the current outputs (after a reviewed change)

   The lock is test/corpus/table-pins.json. Two kinds of pin:

     \"icdar\"  an ICDAR 2013 document scored against its gold `-str.xml` by adjacency relations: every
              non-empty cell's nearest non-empty neighbour to its right and below, per table, pooled per
              document as a multiset (a gold region's col-increment and row-increment place its cells, and a
              row or column may be -1, us-019; text
              is NFC with the Latin ligatures and the no-break spaces taken apart, babashka having no NFKC; without white space; lower case). A regression is fewer true relations or more false
              ones than pinned; a gain is reported and passes (re-pin with --write). A row whose one cell
              spans every column (a section label, `Actual`) is scored both across the row, as emon writes it,
              and in the stub, as some golds have it (D1241): the reading that agrees better counts.
              Dot leaders (three dots or more, or ellipses) are taken out of both texts (D1243).
     \"shape\"  a document with no gold: the SHA-256 of its tables' shapes (page, profile, and each row's
              cells: text, rowspan, colspan). Any change fails: look at it, then --write.

   The inputs are corpus files (corpus/ may be a symlink to another volume, `bb corpus-link`); the
   driver is the plain Rust one (`kin/scripts/emon-rs-build`). Pure babashka."
  (:require [babashka.fs :as fs]
            [babashka.process :as p]
            [cheshire.core :as json]
            [clojure.string :as str]
            [nfc]))

(def lock-path "test/corpus/table-pins.json")

(defn- die [& msg] (binding [*out* *err*] (println "table-pins:" (apply str msg))) (System/exit 1))

(defn- sha256-bytes [^bytes b]
  (let [md (java.security.MessageDigest/getInstance "SHA-256")]
    (apply str (map #(format "%02x" (bit-and % 255)) (.digest md b)))))

(defn- sha256-file [path] (sha256-bytes (fs/read-all-bytes path)))

(def ^:private compat
  {"\uFB00" "ff" "\uFB01" "fi" "\uFB02" "fl" "\uFB03" "ffi" "\uFB04" "ffl" "\uFB05" "st" "\uFB06" "st"
   "\u00A0" " " "\u2007" " " "\u202F" " "})

(defn- norm [s]
  (-> (nfc/normalize (str s))
      (str/replace #"[\uFB00-\uFB06\u00A0\u2007\u202F]" compat)
      (str/replace #"\s+" "")
      ;; D1243: dot leaders are layout, not content: us-001's gold keeps `With a disability............`, emon does not.
      (str/replace #"(?:\.|\u2026|\u00B7){3,}" "")
      str/lower-case))

;; ---- adjacency relations ------------------------------------------------------------------------

(defn- relations
  "The relations of one table's cells ({:r :c :rs :cs :t}, 0- or 1-based alike): for each non-empty
   cell, the nearest non-empty cell to its right in its first row and below in its first column."
  [cells]
  (let [cells (vec cells)
        occ (into {} (for [[i {:keys [r c rs cs]}] (map-indexed vector cells)
                           a (range r (+ r rs)) b (range c (+ c cs))]
                       [[a b] i]))
        mr (reduce max 0 (map #(+ (:r %) (:rs %)) cells))
        mc (reduce max 0 (map #(+ (:c %) (:cs %)) cells))
        text (fn [j] (norm (:t (cells j))))
        seek (fn [i ks] (some (fn [k] (when-let [j (occ k)] (when (and (not= j i) (seq (text j))) j))) ks))]
    (vec (for [[i {:keys [r c rs cs t]}] (map-indexed vector cells)
               :when (seq (norm t))
               [dir ks] [["R" (for [b (range (+ c cs) mc)] [r b])]
                         ["D" (for [a (range (+ r rs) mr)] [a c])]]
               :let [j (seek i ks)]
               :when j]
           (str (norm t) "\u0001" (text j) "\u0001" dir)))))

(defn- unescape [s]
  (-> s (str/replace "&lt;" "<") (str/replace "&gt;" ">") (str/replace "&quot;" "\"")
      (str/replace "&apos;" "'") (str/replace "&amp;" "&")))

(defn- attr [s k]
  (when-let [[_ v] (re-find (re-pattern (str k "=['\"](-?\\d+)['\"]")) s)] (parse-long v)))

(defn gold-relations [xml-path]
  (vec (mapcat
        (fn [table]
          (relations
           (for [region (rest (str/split table #"<region"))
                 :let [ci (or (attr region "col-increment") 0) ri (or (attr region "row-increment") 0)]
                 [_ as content] (re-seq #"<cell([^>]*)>[\s\S]*?<content>([\s\S]*?)</content>" region)
                 :let [r (attr as "start-row") c (attr as "start-col")
                       er (or (attr as "end-row") r) ec (or (attr as "end-col") c)]]
             {:r (+ r ri) :c (+ c ci) :rs (inc (- er r)) :cs (inc (- ec c)) :t (unescape content)})))
        (rest (str/split (slurp xml-path) #"<table")))))

(defn- walk [n] (cons n (mapcat walk (get n "children"))))

(defn- tables [model] (filter #(= "table" (get % "kind")) (walk (get model "body"))))

(defn- rows-of [t]
  (for [g (get t "children") r (get g "children") :when (= "row" (get r "kind"))] r))

(defn- section-label?
  "A row of one cell that spans every column of its table: a section label (`Actual`, `Projected`), which emon writes across
   the row and ICDAR 2013's gold puts in the first column, its stub. Scored as the gold has it: one column wide."
  [row ncols]
  (let [xs (get row "children")]
    (and (= 1 (count xs)) (> ncols 1) (= ncols (or (get (first xs) "colspan") 1)))))

(defn model-relations [model & [stub?]]
  (vec (mapcat
        (fn [t]
          (relations
           (loop [rows (map-indexed vector (rows-of t)) occ #{} out []
                  ncols (reduce max 0 (for [r (rows-of t)] (reduce + (for [x (get r "children")] (or (get x "colspan") 1)))))]
             (if-let [[ri row] (first rows)]
               (let [[occ out] (reduce (fn [[occ out c] x]
                                         (let [c (loop [c c] (if (occ [ri c]) (recur (inc c)) c))
                                               rs (or (get x "rowspan") 1)
                                           cs (if (and stub? (section-label? row ncols)) 1 (or (get x "colspan") 1))]
                                           [(into occ (for [a (range ri (+ ri rs)) q (range c (+ c cs))] [a q]))
                                            (conj out {:r ri :c c :rs rs :cs cs :t (get x "text")})
                                            (+ c cs)]))
                                       [occ out 0] (get row "children"))]
                 (recur (rest rows) occ out ncols))
               out))))
        (tables model))))

(defn- score [gold pred]
  (let [left (frequencies gold)
        tp (first (reduce (fn [[n m] k] (if (pos? (get m k 0)) [(inc n) (update m k dec)] [n m])) [0 left] pred))]
    {"tp" tp "gold_relations" (count gold) "pred" (count pred)}))

;; ---- shapes -------------------------------------------------------------------------------------

(defn shape [model]
  (vec (for [t (tables model)]
         [(get-in t ["at" 0 0]) (get t "profile")
          (vec (for [r (rows-of t)]
                 (vec (for [x (get r "children")] [(get x "text") (or (get x "rowspan") 1) (or (get x "colspan") 1)]))))])))

;; ---- running ------------------------------------------------------------------------------------

(defn- read-model [driver flags input]
  (let [r (apply p/shell {:out :string :err :string :continue true} driver (concat flags ["--out=reconstructed" input]))]
    (when-not (zero? (:exit r)) (die "the driver failed on " input ": " (str/trim (:err r))))
    (json/parse-string (:out r))))

(defn- measure [driver {:strs [kind input gold flags]}]
  (let [model (read-model driver (or flags ["--ocr=0"]) input)]
    (case kind
      ;; A section label's row is scored both ways, across the row as emon writes it and in the stub as some golds have it
      ;; (us-017's `Actual`; us-007's span the row): the two describe one structure, and the reading the gold uses counts.
      "icdar" (let [g (gold-relations gold)
                    a (score g (model-relations model)) b (score g (model-relations model true))
                    net #(- (* 2 (get % "tp")) (get % "pred"))]
                (if (> (net b) (net a)) b a))
      "shape" (let [s (shape model)]
                {"tables" (count s) "rows" (reduce + (map #(count (nth % 2)) s))
                 "shape_sha256" (sha256-bytes (.getBytes (json/generate-string s) "UTF-8"))}))))

(defn- verdict [{:strs [kind] :as pin} got]
  (case kind
    "icdar" (let [false-pin (- (get pin "pred") (get pin "tp")) false-got (- (get got "pred") (get got "tp"))]
              (cond (or (< (get got "tp") (get pin "tp")) (> false-got false-pin)) :regressed
                    (= [(get got "tp") (get got "pred")] [(get pin "tp") (get pin "pred")]) :same
                    :else :gained))
    "shape" (if (= (get got "shape_sha256") (get pin "shape_sha256")) :same :regressed)))

(defn- describe [{:strs [kind] :as pin} got]
  (case kind
    "icdar" (format "tp %d -> %d, false %d -> %d (gold %d)" (get pin "tp") (get got "tp")
                    (- (get pin "pred") (get pin "tp")) (- (get got "pred") (get got "tp")) (get got "gold_relations"))
    "shape" (format "tables %d -> %d, rows %d -> %d" (get pin "tables") (get got "tables") (get pin "rows") (get got "rows"))))

(defn -main [& args]
  (let [write? (some #{"--write"} args)
        driver (or (second (drop-while #(not= "--driver" %) args)) ".cache/emon-rs/target/release/emon-rs")
        ids (set (remove #(or (str/starts-with? % "--") (= % driver)) args))
        lock (json/parse-string (slurp lock-path))
        cases (get lock "cases")]
    (when-not (fs/executable? driver) (die "no driver at " driver ": build it with kin/scripts/emon-rs-build, or pass --driver"))
    (when-not (fs/exists? "corpus/tables") (die "the corpus is not reachable (bb corpus-link --check)"))
    (let [results
          (vec (for [{:strs [id input] :as pin} cases]
                 (if (and (seq ids) (not (ids id)))
                   [pin :skipped]
                   (let [sha (sha256-file input)]
                     (when-not (or (= sha (get pin "sha256")) (and write? (nil? (get pin "sha256"))))
                       (die id ": " input " is not the pinned file (sha256 differs)"))
                     (let [got (assoc (measure driver pin) "sha256" sha)
                           v (if (get pin "tp" (get pin "shape_sha256")) (verdict pin got) :new)]
                         (println (format "  %-9s %-22s %s" (name v) id (describe (if (= v :new) (merge pin got) pin) got)))
                         [(if write? (merge pin got) pin) v])))))
          bad (count (filter #(= :regressed (second %)) results))]
      (if write?
        (do (spit lock-path (str (json/generate-string (assoc lock "cases" (mapv first results)) {:pretty true}) "\n"))
            (println "table-pins: wrote" lock-path))
        (do (println (format "table-pins: %d pinned, %d regressed, %d gained" (count (remove #(= :skipped (second %)) results))
                             bad (count (filter #(= :gained (second %)) results))))
            (when (pos? bad) (System/exit 1)))))))

(when (= *file* (System/getProperty "babashka.file")) (apply -main *command-line-args*))
