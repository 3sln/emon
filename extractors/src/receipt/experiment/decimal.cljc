(ns receipt.experiment.decimal
  (:require [clojure.string :as str]
            [receipt.experiment.text :as text]))

(defn- without-leading-zeroes [digits]
  (let [trimmed (str/replace digits #"^0+" "")]
    (if (empty? trimmed) "0" trimmed)))

(defn- amount [sign integral fraction interpretation ambiguous?]
  (let [integral (without-leading-zeroes integral)
        coefficient (without-leading-zeroes (str integral fraction))
        sign (if (= coefficient "0") 1 sign)]
    {:decimal (str (when (= sign -1) "-") integral
                   (when (seq fraction) (str "." fraction)))
     :coefficient coefficient
     :scale (count fraction)
     :sign sign
     :integral integral
     :fraction fraction
     :interpretation interpretation
     :ambiguous-separator? ambiguous?}))

(defn parse-decimal
  "Parse printed decimal/grouping syntax without a host floating-point value.
   Optional :decimal-separator is \".\" or \",\". Unknown single 3-digit
   separators use conventional grouping but retain an explicit ambiguity flag.
   Fractional precision is preserved; no two-decimal currency assumption."
  ([raw] (parse-decimal raw {}))
  ([raw {:keys [decimal-separator]}]
   (let [raw (-> (text/normalize-digits raw)
                 (str/replace "−" "-")
                 (str/replace "٫" ".")
                 (str/replace "٬" ",")
                 (str/replace #"[ \u00a0\u202f]" ""))
         negative? (str/starts-with? raw "-")
         unsigned (str/replace raw #"^[+-]" "")
         sign (if negative? -1 1)
         dots (count (re-seq #"\." unsigned))
         commas (count (re-seq #"," unsigned))
         last-dot (str/last-index-of unsigned ".")
         last-comma (str/last-index-of unsigned ",")]
     (when (and (<= 1 (count unsigned) 128)
                (re-matches #"[0-9]+(?:[.,][0-9]+)*" unsigned))
       (cond
         (and (zero? dots) (zero? commas))
         (amount sign unsigned "" :integer false)

         (and (pos? dots) (pos? commas))
         (let [separator (if (> last-dot last-comma) "." ",")
               position (max last-dot last-comma)
               integral (subs unsigned 0 position)
               fraction (subs unsigned (inc position))
               groups (str/split integral #"[.,]")]
           (when (and (<= 1 (count (first groups)) 3)
                      (every? #(= 3 (count %)) (rest groups)))
             (amount sign (apply str groups) fraction :mixed-separators false)))

         :else
         (let [separator (if (pos? dots) "." ",")
               groups (str/split unsigned #"[.,]")
               integral (first groups)
               fraction (last groups)
               grouped? (and (<= 1 (count integral) 3)
                             (every? #(= 3 (count %)) (rest groups)))]
           (cond
             (= separator decimal-separator)
             (when (= 2 (count groups))
               (amount sign integral fraction :configured-decimal false))

             (and decimal-separator (not= separator decimal-separator))
             (when grouped?
               (amount sign (apply str groups) "" :configured-grouping false))

             (> (count groups) 2)
             (when grouped?
               (amount sign (apply str groups) "" :repeated-grouping false))

             grouped?
             (let [grouped (amount sign (str integral fraction) "" :three-digit-grouping true)
                   fractional (amount sign integral fraction :decimal false)]
               (assoc grouped :alternatives [(:decimal grouped) (:decimal fractional)]))

             :else
             (amount sign integral fraction :decimal false))))))))

(defn value-key [{:keys [sign integral fraction]}]
  (let [fraction (str/replace fraction #"0+$" "")]
    (str (when (= -1 sign) "-") integral (when (seq fraction) (str "." fraction)))))

(defn compare-amounts [a b]
  (let [sign-comparison (compare (:sign a) (:sign b))]
    (cond
      (not (zero? sign-comparison))
      sign-comparison

      :else
      (let [integral-length (compare (count (:integral a)) (count (:integral b)))
            integral-value (compare (:integral a) (:integral b))
            width (max (:scale a) (:scale b))
            padded (fn [x] (str (:fraction x) (apply str (repeat (- width (:scale x)) "0"))))
            fraction-value (compare (padded a) (padded b))
            magnitude (cond
                        (not (zero? integral-length)) integral-length
                        (not (zero? integral-value)) integral-value
                        :else fraction-value)]
        (* (:sign a) magnitude)))))
