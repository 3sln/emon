(ns receipt.experiment.temporal
  (:require [clojure.string :as str]
            [receipt.experiment.text :as text]))

(defn leap-year? [year]
  (and (zero? (mod year 4))
       (or (not (zero? (mod year 100))) (zero? (mod year 400)))))

(defn valid-date? [year month day]
  (and (every? integer? [year month day])
       (<= 1900 year 2199)
       (<= 1 month 12)
       (<= 1 day (nth [31 (if (leap-year? year) 29 28) 31 30 31 30 31 31 30 31 30 31]
                      (dec month)))))

(defn- iso-date [year month day]
  (when (valid-date? year month day)
    (str year "-" (text/pad2 month) "-" (text/pad2 day))))

(defn- full-year [raw]
  (let [year (text/small-integer raw)]
    (when year (if (= 2 (count raw)) (+ 2000 year) year))))

(def month-numbers
  {"jan" 1 "feb" 2 "fev" 2 "mar" 3 "apr" 4 "abr" 4
   "may" 5 "mai" 5 "jun" 6 "jul" 7 "aug" 8 "ago" 8
   "sep" 9 "set" 9 "oct" 10 "out" 10 "nov" 11 "dec" 12 "dez" 12})

(defn- month-number [raw]
  (get month-numbers (subs (str/lower-case raw) 0 (min 3 (count raw)))))

(def date-patterns
  [[:year-first #"([0-9]{4})\s*[-/.]\s*([0-9]{1,2})\s*[-/.]\s*([0-9]{1,2})"]
   [:numeric #"([0-9]{1,2})\s*[-/.]\s*([0-9]{1,2})\s*[-/.]\s*([0-9]{4}|[0-9]{2})"]
   [:written-day-first #"([0-9]{1,2})[ .-]*([A-Za-zÀ-ÿ]+)[ ,.'’`-]+([0-9]{4}|[0-9]{2})"]
   [:written-month-first #"([A-Za-zÀ-ÿ]+)[ .-]*([0-9]{1,2})[ ,.'’`-]+([0-9]{4}|[0-9]{2})"]])

(defn- interpret-date [kind {:keys [groups raw] :as match} options]
  (let [[a b c] groups
        x (text/small-integer a)
        y (text/small-integer b)
        year (if (= kind :year-first) x (full-year c))
        [month day ambiguity]
        (case kind
          :year-first [y (text/small-integer c) false]
          :written-day-first [(month-number b) x false]
          :written-month-first [(month-number a) y false]
          :numeric (cond
                     (and x (> x 12)) [y x false]
                     (and y (> y 12)) [x y false]
                     (= x y) [x y false]
                     (= "day-first" (some-> (:date-order options) name)) [y x false]
                     (= "month-first" (some-> (:date-order options) name)) [x y false]
                     ;; Dotted numerical dates conventionally use day.month.year.
                     (str/includes? raw ".") [y x false]
                     :else [nil nil true]))
        value (iso-date year month day)
        alternatives (when ambiguity
                       (vec (distinct (keep identity [(iso-date year x y) (iso-date year y x)]))))]
    (when (or value (seq alternatives))
      (assoc match :kind :date :value value :date-format kind
             :ambiguous? (boolean ambiguity) :alternatives alternatives))))

(defn dates
  ([raw] (dates raw {}))
  ([raw options]
   (let [text (text/normalize-digits raw)]
     (->> date-patterns
          (mapcat (fn [[kind pattern]]
                    (keep #(when (text/isolated-span? text %)
                             (interpret-date kind % options))
                          (text/matches pattern text))))
          (sort-by (juxt :start :length))
          (reduce (fn [found candidate]
                    (if (some #(text/overlaps? candidate %) found)
                      found
                      (conj found candidate))) [])
          vec))))

(def time-pattern #"([0-9]{1,2}):[ ]*([0-9]{2})(?::[ ]*([0-9]{2}))?(?:[ ]*([AaPp](?:[Mm])?)(?![A-Za-z0-9]))?")

(defn times
  ([raw] (times raw {}))
  ([raw options]
  (let [text (text/normalize-digits raw)
        pattern (if (:allow-dot-time? options)
                  #"([0-9]{1,2})[:.][ ]*([0-9]{2})(?:[:.][ ]*([0-9]{2}))?(?:[ ]*([AaPp](?:[Mm])?)(?![A-Za-z0-9]))?"
                  time-pattern)]
    (->> (concat
           ;; Seconds are unnecessary for minute-level extraction. An observed
           ;; meridiem disambiguates the hour even when printed seconds are
           ;; unreadable; retain that loss explicitly, never guess a digit.
           (map #(assoc % :unreadable-seconds? true)
                (filter #(and (not (re-matches #"[0-9]{2}" (nth (:groups %) 2)))
                              (or (nth (:groups %) 3)
                                  (> (text/small-integer (first (:groups %))) 12)))
                        (text/matches #"([0-9]{1,2}):[ ]*([0-9]{2}):[ ]*([^\s:]{1,2})(?:[ ]*([AaPp](?:[Mm])?)(?![A-Za-z0-9]))?" text)))
           (text/matches pattern text))
         (keep (fn [{:keys [groups] :as match}]
                 (let [[hour minute second meridiem] groups
                       hour (text/small-integer hour)
                       minute (text/small-integer minute)
                       second (when-not (:unreadable-seconds? match)
                                (when second (text/small-integer second)))
                       pm? (contains? #{"pm" "p"} (some-> meridiem str/lower-case))
                       am? (contains? #{"am" "a"} (some-> meridiem str/lower-case))
                       hour24 (cond
                                (and pm? (< hour 12)) (+ hour 12)
                                (and am? (= hour 12)) 0
                                :else hour)]
                   (when (and (text/isolated-span? text match)
                              (or (not= ":" (text/char-at text (+ (:start match) (:length match))))
                                  (boolean (re-find #"\s$" (:raw match))))
                              (<= 0 hour 23) (<= 0 minute 59)
                              (or (nil? second) (<= 0 second 59))
                              (or (nil? meridiem) (<= 1 hour 12)))
                     (assoc match :kind :time
                            :value (str (text/pad2 hour24) ":" (text/pad2 minute))
                            :seconds second)))))
         (reduce (fn [found candidate]
                   (if (some #(text/overlaps? candidate %) found) found (conj found candidate))) [])
         vec))))

(defn structured-number-spans [raw]
  ;; Even an invalid-looking date/time must not donate its pieces as money.
  ;; This classifies syntax only; it does not repair a date or invent a value.
  (let [text (text/normalize-digits raw)]
    (vec (concat (text/matches #"[0-9]{1,4}\s*[-/.]\s*[0-9]{1,2}\s*[-/.]\s*[0-9]{1,4}" text)
                 (text/matches #"[0-9]{1,2}:[ ]*[0-9]{2}(?::[ ]*[0-9]{2})?" text)
                 (dates text {})))))
