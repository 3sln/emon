(ns receipt.experiment.labels
  (:require [clojure.string :as str]
            [receipt.experiment.text :as text]))

(defn- boundary? [scalar]
  (or (nil? scalar)
      (boolean (re-matches #"[\s\d]" scalar))
      ;; Explicit Unicode punctuation/currency data works identically on
      ;; JVM and JS; JS property escapes require flags unavailable to #"".
      (contains? #{":" ";" "," "." "!" "?" "-" "–" "—" "/" "\\"
                   "(" ")" "[" "]" "{" "}" "'" "\"" "=" "+" "*"
                   "€" "£" "$" "¥" "₹" "₩" "₽" "،" "؛" "؟" "：" "，" "。"}
                 scalar)))

(defn- occurrences [printed phrase]
  (let [characters (vec (text/scalars printed))
        width (text/scalar-count phrase)
        target (str/lower-case phrase)]
    (when (pos? width)
      (keep (fn [start]
              (let [end (+ start width)]
                (when (and (boundary? (get characters (dec start)))
                           (boundary? (get characters end))
                           (= target (str/lower-case (apply str (subvec characters start end)))))
                  {:start start :length width})))
            (range (inc (- (count characters) width)))))))

(defn- overlap? [a b]
  (and (< (:start a) (+ (:start b) (:length b)))
       (< (:start b) (+ (:start a) (:length a)))))

(defn lexical-marks
  "Exact case-insensitive phrase evidence with scalar offsets. No embeddings or geometry."
  [printed rules]
  (let [matches (vec
    (mapcat
      (fn [{:keys [tag include exclude]}]
        (let [excluded (mapcat #(occurrences printed %) exclude)]
          (for [phrase include
                span (occurrences printed phrase)
                :when (not-any? #(overlap? span %) excluded)]
            (assoc span :tag tag :source "lexical"))))
      rules))]
    ;; A longer exact lexical phrase is the supplied semantic label: "Total
    ;; payments" must not acquire the role of its shorter "Total" substring.
    (filterv (fn [match]
               (not-any? #(and (> (:length %) (:length match))
                               (<= (:start %) (:start match))
                               (>= (+ (:start %) (:length %))
                                   (+ (:start match) (:length match))))
                         matches))
             matches)))
