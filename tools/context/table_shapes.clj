;; bb -cp tools:tools/lib tools/context/table_shapes.clj [DRIVER]
;; Digital-only ICDAR 2013 diagnostic. Never change the reference or the Model.
;; The two counterfactuals keep the scorer's table pairs fixed.
(require '[babashka.fs :as fs]
         '[babashka.process :as p]
         '[cheshire.core :as json]
         '[table.abscore :as a]
         '[accuracy.score :as s])

(def driver (or (first *command-line-args*) ".cache/emon-rs/target/release/emon-rs"))
(defn shape [t] [(a/n-rows t) (a/n-cols t)])

(defn occupied-shape [t]
  ;; Count rows covered by cells, including rowspans, and the rightmost column.
  (let [cells (a/grid t)]
    [(count (set (mapcat #(range (:r %) (+ (:r %) (:rs %))) cells)))
     (apply max 0 (map #(+ (:c %) (:cs %)) cells))]))

(defn prose-edges [t]
  ;; A diagnostic proxy for a title or note. Long merged cells can also be data.
  (let [rows (for [g (t "children") :when (= "rowgroup" (g "kind"))
                   r (g "children") :when (= "row" (r "kind"))] r)
        prose? (fn [r]
                 (let [[c & more] (r "children")]
                   (and c (empty? more) (= (c "colspan") (t "columns"))
                        (>= (count (c "text")) 60))))]
    (if (and (> (count rows) 2) (>= (a/n-cols t) 3))
      (count (filter prose? [(first rows) (last rows)])) 0)))

(defn pair-counts [reference prediction]
  (let [expected (shape reference)
        actual (shape prediction)
        occupied (occupied-shape reference)
        n (prose-edges prediction)
        trimmed (update actual 0 - n)]
    {:exact (if (= expected actual) 1 0)
     :rows (if (= (first expected) (first actual)) 1 0)
     :columns (if (= (second expected) (second actual)) 1 0)
     :occupied-gain (if (and (not= expected actual) (= occupied actual)) 1 0)
     :occupied-loss (if (and (= expected actual) (not= occupied actual)) 1 0)
     :prose-candidates (if (pos? n) 1 0)
     :prose-gain (if (and (not= expected actual) (= expected trimmed)) 1 0)
     :prose-loss (if (and (= expected actual) (not= expected trimmed)) 1 0)}))

(defn counts [gold model]
  (let [ref (s/blocks (get-in (a/norm-gold gold model) ["model" "body"]) #{"table"})
        pred (s/blocks (model "body") #{"table"})
        pairs (if (and (seq ref) (seq pred)) (s/match ref pred) [])]
    (reduce (fn [totals [i j]] (merge-with + totals (pair-counts (ref i) (pred j))))
            {:documents 1 :reference (count ref) :predicted (count pred) :matched (count pairs)}
            pairs)))

(let [files (sort (fs/glob "corpus/_gold/icdar2013" "*.gold.json"))]
  (when (empty? files) (throw (ex-info "ICDAR 2013 gold missing" {})))
  (doseq [mode ["legacy" "scored"]]
    (println mode
             (reduce (fn [totals file]
                       (let [gold (a/read-json (str file))
                             pdf (str "corpus/" (get-in gold ["provenance" "pdf"]))
                             result (p/shell {:out :string} driver "--ocr=0" (str "--tables=" mode) pdf)]
                         (merge-with + totals (counts gold (json/parse-string (:out result))))))
                     {} files))))
