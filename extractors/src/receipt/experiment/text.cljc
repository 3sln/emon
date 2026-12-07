(ns receipt.experiment.text
  (:require [clojure.string :as str]))

(defn scalars [text]
  ;; Emitted mark offsets count Unicode scalars, while JVM/JS string indexes use
  ;; UTF-16. The pair alternative makes the same scalar sequence on both hosts.
  (vec (re-seq #"[\uD800-\uDBFF][\uDC00-\uDFFF]|[\s\S]" (or text ""))))

(defn scalar-count [text]
  (count (scalars text)))

(defn scalar-slice [text start length]
  (when (and (integer? start) (integer? length))
    (let [characters (scalars text)
          end (+ start length)]
      (when (<= 0 start end (count characters))
        (apply str (subvec characters start end))))))

(def digit-values
  {"0" 0 "1" 1 "2" 2 "3" 3 "4" 4
   "5" 5 "6" 6 "7" 7 "8" 8 "9" 9})

(defn small-integer [text]
  ;; Only calendar/time components use host integers; money never does.
  (when (and (string? text) (<= 1 (count text) 4)
             (re-matches #"[0-9]+" text))
    (reduce (fn [n c] (+ (* n 10) (get digit-values (str c)))) 0 text)))

(def unicode-digits
  (zipmap (map str "٠١٢٣٤٥٦٧٨٩۰۱۲۳۴۵۶۷۸۹")
          (map str "01234567890123456789")))

(defn normalize-digits [text]
  (apply str (map #(get unicode-digits % %) (scalars (or text "")))))

(defn matches [pattern text]
  ;; Preserve original scalar spans without relying on host-specific regex APIs.
  (loop [found (seq (re-seq pattern text))
         utf16-offset 0
         result []]
    (cond
      (nil? found)
      result

      :else
      (let [match (first found)
            raw (if (string? match) match (first match))
            at (str/index-of text raw utf16-offset)
            start (scalar-count (subs text 0 at))]
        (recur (next found)
               (+ at (count raw))
               (conj result {:raw raw
                             :groups (if (string? match) [] (vec (rest match)))
                             :start start
                             :length (scalar-count raw)}))))))

(defn overlaps? [a b]
  (and (< (:start a) (+ (:start b) (:length b)))
       (< (:start b) (+ (:start a) (:length a)))))

(defn char-at [text index]
  (when (<= 0 index (dec (scalar-count text)))
    (scalar-slice text index 1)))

(defn isolated-span? [text {:keys [start length]}]
  (let [before (char-at text (dec start))
        after (char-at text (+ start length))]
    (not (or (and before (re-matches #"[A-Za-z0-9_]" before))
             (and after (re-matches #"[A-Za-z0-9_]" after))))))

(defn pad2 [n]
  (str (when (< n 10) "0") n))
