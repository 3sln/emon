(ns receipt.experiment.money
  (:require [clojure.string :as str]
            [receipt.experiment.decimal :as decimal]
            [receipt.experiment.temporal :as temporal]
            [receipt.experiment.text :as text]))

(def currency-aliases
  [{:text "US$" :code "USD"} {:text "USD" :code "USD"}
   {:text "EUR" :code "EUR"} {:text "GBP" :code "GBP"}
   {:text "IDR" :code "IDR"} {:text "Rp" :code "IDR"}
   {:text "NOK" :code "NOK"} {:text "SEK" :code "SEK"}
   {:text "DKK" :code "DKK"} {:text "AUD" :code "AUD"}
   {:text "CAD" :code "CAD"} {:text "JPY" :code "JPY"}
   {:text "CNY" :code "CNY"} {:text "KWD" :code "KWD"}
   {:text "BHD" :code "BHD"} {:text "OMR" :code "OMR"}
   {:text "JOD" :code "JOD"} {:text "TND" :code "TND"}
   {:text "EGP" :code "EGP"} {:text "€" :code "EUR"}
   {:text "£" :code "GBP"} {:text "$" :code nil}
   {:text "¥" :code nil} {:text "kr" :code nil}
   {:text "جنيه" :code nil}])

(defn- word-character? [character]
  (and character (boolean (re-matches #"[A-Za-z0-9_]" character))))

(defn- adjacent-currency [raw start length]
  (let [characters (text/scalars raw)
        before (str/trim (apply str (take start characters)))
        after (str/trim (apply str (drop (+ start length) characters)))
        lower-before (str/lower-case before)
        lower-after (str/lower-case after)]
    (some
      (fn [{token :text :as alias}]
        (let [lower-token (str/lower-case token)
              prefix? (str/ends-with? lower-before lower-token)
              suffix? (str/starts-with? lower-after lower-token)
              prefix-boundary (when (and prefix? (> (count before) (count token)))
                                (subs before (- (count before) (count token) 1)
                                      (- (count before) (count token))))
              suffix-boundary (when (and suffix? (> (count after) (count token)))
                                (subs after (count token) (inc (count token))))]
          (when (or (and prefix? (not (word-character? prefix-boundary)))
                    (and suffix? (not (word-character? suffix-boundary))))
            (assoc alias :position (if prefix? :prefix :suffix)))))
      currency-aliases)))

(def number-pattern
  #"[+-]?(?:[0-9]{1,3}(?:[ \u00a0\u202f][0-9]{3})+(?:[.,][ \u00a0\u202f]*[0-9]+)?|[0-9]+(?:[.,][ \u00a0\u202f]*[0-9]+)*)")

(defn candidates
  ([raw] (candidates raw {}))
  ([raw options]
   (let [raw (-> (text/normalize-digits raw)
                 (str/replace "−" "-")
                 (str/replace "٫" ".")
                 (str/replace "٬" ","))
         blocked (temporal/structured-number-spans raw)]
     (->> (text/matches number-pattern raw)
          (keep
            (fn [{:keys [start length] token :raw :as match}]
              (let [currency (adjacent-currency raw start length)
                    prefix-text (str/trim (or (text/scalar-slice raw 0 start) ""))
                    prefix-sign (when (= :prefix (:position currency))
                                  (let [before-currency (str/trim (subs prefix-text 0 (- (count prefix-text) (count (:text currency)))))]
                                    (when (str/ends-with? before-currency "-") "-")))
                    before (text/char-at raw (dec start))
                    after (text/char-at raw (+ start length))
                    tail (str/trim (or (text/scalar-slice raw (+ start length)
                                                         (- (text/scalar-count raw) start length)) ""))
                    formatted? (boolean (re-find #"[., \u00a0\u202f]" token))
                    spaced-groups (re-seq #"[.,][ \u00a0\u202f]+([0-9]+)" token)
                    valid-spaced? (every? #(<= 2 (count (second %)) 3) spaced-groups)
                    digits (str/replace token #"[^0-9]" "")
                    invalid-boundary? (or (and (word-character? before)
                                               (not= :prefix (:position currency)))
                                          (and (word-character? after)
                                               (not= :suffix (:position currency)))
                                          (contains? #{"/" "*" "#"} before)
                                          (contains? #{"/" ":"} after)
                                          (and (= "-" after)
                                               (re-matches #"[0-9]" (or (text/char-at raw (+ start length 1)) ""))))
                    amount (decimal/parse-decimal (str prefix-sign token) options)]
                (when (and amount
                           valid-spaced?
                           (not invalid-boundary?)
                           (not (str/starts-with? tail "%"))
                           (not-any? #(text/overlaps? match %) blocked)
                           ;; Long unformatted identifiers are not money merely
                           ;; because a label recognizer supplied a mistaken tag.
                           (or formatted? currency (< (count digits) 9)))
                  (assoc match :kind :money :amount amount
                         :currency (:code currency)
                         :currency-symbol (:text currency)
                         :currency-evidence currency
                         :prefix-sign prefix-sign
                         :formatted? formatted?
                         :value-key (decimal/value-key amount))))))
          vec))))

(defn currencies [raw]
  (let [lower (str/lower-case raw)]
    (vec
      (mapcat
        (fn [{token :text :as alias}]
          (loop [offset 0
                 result []]
            (let [at (str/index-of lower (str/lower-case token) offset)]
              (cond
                (nil? at)
                result

                :else
                (let [start (text/scalar-count (subs raw 0 at))
                      span {:start start :length (text/scalar-count token)}
                      valid? (text/isolated-span? raw span)]
                  (recur (+ at (count token))
                         (cond-> result valid? (conj (merge alias span)))))))))
        currency-aliases))))
