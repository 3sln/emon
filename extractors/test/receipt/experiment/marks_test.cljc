(ns receipt.experiment.marks-test
  (:require [clojure.string :as str]
            #?(:clj [clojure.test :refer [deftest is testing]]
               :cljs [cljs.test :refer-macros [deftest is testing]])
            [receipt.experiment.decimal :as decimal]
            [receipt.experiment.temporal :as temporal]
            [receipt.experiment.text :as text]
            [receipt.experiment.money :as money]
            [receipt.experiment.marks :as marks]))

(defn mark [printed label role]
  (let [index (str/index-of printed label)]
    {:tag (str "receipt/" (name role))
     :source "financial"
     :start (text/scalar-count (subs printed 0 index))
     :length (text/scalar-count label)}))

(defn paragraph
  ([id printed] {:id id :kind "paragraph" :text printed})
  ([id printed label role]
   (assoc (paragraph id printed) :marks [(mark printed label role)])))

(defn row [id & cells]
  {:id id :kind "row"
   :children (mapv #(assoc % :kind "cell") cells)})

(defn document [& children]
  {:emon "1.3" :body {:id 0 :kind "document" :children (vec children)}})

(defn extract [doc & [options]]
  (marks/extract-receipt doc (or options {})))

(deftest exact-decimal-precision-and-scale
  (testing "Amounts never traverse host Float/Number/BigDecimal"
    (let [amount (decimal/parse-decimal "90071992547409931234567890.1234")]
      (is (= "90071992547409931234567890.1234" (:decimal amount)))
      (is (= "900719925474099312345678901234" (:coefficient amount)))
      (is (= 4 (:scale amount)))))
  (is (= "1234.56" (:decimal (decimal/parse-decimal "1,234.56"))))
  (is (= "1234.56" (:decimal (decimal/parse-decimal "1.234,56"))))
  (is (= "1234.56" (:decimal (decimal/parse-decimal "1 234,56"))))
  (is (= "1.234" (:decimal (decimal/parse-decimal "1.234" {:decimal-separator "."})))))

(deftest ambiguity-and-signed-zero-are-explicit
  (let [amount (decimal/parse-decimal "31.000")]
    (is (:ambiguous-separator? amount))
    (is (= ["31000" "31.000"] (:alternatives amount))))
  (is (= "-12.50" (:decimal (decimal/parse-decimal "−12.50"))))
  (is (= "0.00" (:decimal (decimal/parse-decimal "-0.00"))))
  (is (= (decimal/value-key (decimal/parse-decimal "83.50"))
         (decimal/value-key (decimal/parse-decimal "83.5")))))

(deftest decimal-order-is-exact
  (doseq [[a b] [["9007199254740993.01" "9007199254740993.02"]
                 ["-200.00" "-2.00"] ["0.001" "0.002"]]]
    (is (neg? (decimal/compare-amounts (decimal/parse-decimal a {:decimal-separator "."})
                                      (decimal/parse-decimal b {:decimal-separator "."}))))))

(deftest calendar-validation-is-pure
  (is (temporal/valid-date? 2000 2 29))
  (is (not (temporal/valid-date? 1900 2 29)))
  (is (not (temporal/valid-date? 2025 2 29)))
  (is (not (temporal/valid-date? 2026 4 31)))
  (is (empty? (temporal/dates "Date: 2025-02-29"))))

(deftest dates-cover-numeric-and-written-forms
  (doseq [[printed expected] [["2026-04-02" "2026-04-02"]
                              ["16/09/2021" "2021-09-16"]
                              ["25 Abril 2026" "2026-04-25"]
                              ["Apr 2, 2026" "2026-04-02"]
                              ["2 Apr'26" "2026-04-02"]
                              ["SEP16 21" "2021-09-16"]]]
    (is (= expected (:value (first (temporal/dates printed)))) printed)))

(deftest ambiguous-date-needs-context
  (is (nil? (:value (first (temporal/dates "10/05/2021")))))
  (is (= "2021-05-10" (:value (first (temporal/dates "10/05/2021" {:date-order :day-first})))))
  (let [result (extract (document (paragraph 1 "Date: 10/05/2021" "Date" :date)))]
    (is (get-in result [:selection :date :requires-review?]))
    (is (some #(= :ambiguous-numeric-date (:code %)) (:diagnostics result)))))

(deftest time-normalizes-once-without-a-clock
  (is (= "17:23" (:value (first (temporal/times "5:23:59 PM")))))
  (is (= "00:10" (:value (first (temporal/times "12:10am")))))
  (is (empty? (temporal/times "25:10")))
  (is (empty? (temporal/times "17:23 PM"))))

(deftest typed-money-excludes-calendar-time-identifiers-and-percentages
  (is (empty? (money/candidates "2026-04-02 10:13:25 PM")))
  (is (empty? (money/candidates "AB12345 123456789012 18.00% 719-235-5000")))
  (is (= ["47.25"] (mapv (comp :decimal :amount) (money/candidates "2026-04-02 USD47.25 10:13"))))
  (let [result (extract (document (paragraph 1 "SETTLED: 4/20/2017 10:13:25 PM" "SETTLED" :total)))]
    (is (nil? (get-in result [:prediction :total])))
    (is (empty? (get-in result [:candidates :total])))))

(deftest direct-mark-and-supplied-row-are-used
  (let [result (extract (document (paragraph 1 "Grand total: €47,25" "Grand total" :grand-total)))]
    (is (= "47.25" (get-in result [:prediction :total])))
    (is (= "EUR" (get-in result [:prediction :currency]))))
  (let [result (extract (document (row 1
                                     (paragraph 2 "Total" "Total" :total)
                                     (paragraph 3 "2")
                                     (paragraph 4 "83.50"))))]
    (is (= "83.50" (get-in result [:prediction :total])))
    (is (= :same-row-right (get-in result [:evidence :total :relation])))))

(deftest one-bounded-sibling-value-is-not-a-table-repair
  (is (= "83.50" (get-in (extract (document (paragraph 1 "Total" "Total" :total)
                                            (paragraph 2 "83.50"))) [:prediction :total])))
  (is (nil? (get-in (extract (document (paragraph 1 "Total" "Total" :total)
                                      (paragraph 2 "40.00")
                                      (paragraph 3 "8.00")
                                      (paragraph 4 "48.00"))) [:prediction :total]))))

(deftest provided-mark-boundaries-separate-financial-roles
  (let [printed "Subtotal 10.00 Total 12.00 Cash 20.00 Change 8.00"
        node (assoc (paragraph 1 printed) :marks
                    [(mark printed "Subtotal" :subtotal) (mark printed "Total" :total)
                     (mark printed "Cash" :cash) (mark printed "Change" :change)])
        result (extract (document node))]
    (is (= "12.00" (get-in result [:prediction :total])))))

(deftest currency-does-not-assume-usd-from-a-bare-dollar
  (let [result (extract (document (paragraph 1 "Total $12.50" "Total" :total)))]
    (is (= "$" (get-in result [:prediction :currency-symbol])))
    (is (nil? (get-in result [:prediction :currency]))))
  (is (= "KWD" (get-in (extract (document (paragraph 1 "Total KWD1.234" "Total" :total))
                                {:decimal-separator "."}) [:prediction :currency]))))

(deftest separate-date-and-time-fields-remain-usable
  (let [result (extract (document (paragraph 1 "Date: 2026-04-02" "Date" :date)
                                  (paragraph 2 "Time: 17:23" "Time" :time)
                                  (paragraph 3 "Total 83.50" "Total" :total)))]
    (is (= "2026-04-02" (get-in result [:prediction :date])))
    (is (= "17:23" (get-in result [:prediction :time])))))

(deftest row-date-label-is-associated-with-only-its-existing-row
  (let [result (extract (document
                         (row 1 (paragraph 2 "Date" "Date" :date) (paragraph 3 "2026-04-02"))
                         (row 4 (paragraph 5 "Due date" "Due date" :due-date) (paragraph 6 "2026-05-02"))))]
    (is (= "2026-04-02" (get-in result [:prediction :date])))
    (is (= :same-row-right (get-in result [:evidence :date :relation])))))

(deftest competing-totals-abstain-and-identical-repeats-do-not-sum
  (let [conflict (extract (document (paragraph 1 "Total 47.25" "Total" :total)
                                    (paragraph 2 "Total 51.25" "Total" :total)))
        repeated (extract (document (paragraph 1 "Total 47.25" "Total" :total)
                                    (paragraph 2 "Total 47.25" "Total" :total)))]
    (is (nil? (get-in conflict [:prediction :total])))
    (is (get-in conflict [:selection :total :conflict?]))
    (is (= "47.25" (get-in repeated [:prediction :total])))))

(deftest semantic-strength-beats-late-identifiers-and-item-prices
  (let [result (extract (document (paragraph 1 "Grand total 47.25" "Grand total" :grand-total)
                                  (paragraph 2 "Paid 99.00" "Paid" :payment)
                                  (paragraph 3 "Order 912345678901")
                                  (paragraph 4 "Item 500.00")))]
    (is (= "47.25" (get-in result [:prediction :total])))))

(deftest unicode-scalar-label-spans-are-preserved
  (let [printed "🧾 Total €12.50"
        node (paragraph 1 printed "Total" :total)
        result (extract (document node))]
    (is (= 2 (get-in node [:marks 0 :start])))
    (is (= "12.50" (get-in result [:prediction :total])))
    (is (= "Total" (get-in result [:evidence :total :label :printed-label])))))

(defn geometry-noise [value]
  (cond
    (map? value) (assoc (into {} (map (fn [[k v]] [k (geometry-noise v)])) value)
                       :at [[999 900 1 0 0]] :pages [{:n 999 :h 1}] :layout [])
    (vector? value) (mapv geometry-noise value)
    :else value))

(deftest coordinates-pages-and-model-confidence-never-select-fields
  (let [input (document (paragraph 1 "Total 83.50" "Total" :total)
                        (paragraph 2 "Date 2026-04-02" "Date" :date)
                        (paragraph 3 "Time 18:29" "Time" :time))
        result (extract input)]
    (is (= (:prediction result) (:prediction (extract (geometry-noise input)))))
    (is (= result (extract input)))))

(deftest category-configuration-and-output-are-portable-data
  (let [result (extract (document (paragraph 1 "hotel pizza hotel"))
                        {:type-keywords {:CategoryA ["hotel"] :CategoryB ["pizza"]}})]
    (is (= "CategoryA" (get-in result [:prediction :category])))
    (is (= 2 (get-in result [:selection :category :scores "CategoryA" :score])))))

(deftest overlapping-negative-mark-roles-have-stable-output
  (let [printed "Subtotal 12.00"
        a (mark printed "Subtotal" :subtotal)
        b (mark printed "Subtotal" :tax)
        input (fn [ms] (document (assoc (paragraph 1 printed) :marks ms)))
        x (extract (input [a b]))
        y (extract (input [b a]))]
    (is (= (:prediction x) (:prediction y)))
    (is (nil? (get-in x [:prediction :total])))))

(def label-rules
  [{:tag "receipt/total" :include ["Total" "المجموع"] :exclude ["Total quantity"]}
   {:tag "receipt/grand-total" :include ["Grand total"] :exclude []}
   {:tag "receipt/subtotal" :include ["Subtotal"] :exclude []}
   {:tag "receipt/cash" :include ["Cash"] :exclude []}])

(deftest modes-have-independent-label-evidence
  (let [plain (document (paragraph 1 "Total 12.50"))
        options {:label-rules label-rules}
        wrong (document (paragraph 1 "Subtotal 12.50" "Subtotal" :total))]
    (is (nil? (get-in (extract plain (assoc options :label-mode "marks")) [:prediction :total])))
    (is (= "12.50" (get-in (extract plain (assoc options :label-mode "text")) [:prediction :total])))
    (is (= "12.50" (get-in (extract wrong (assoc options :label-mode "marks")) [:prediction :total])))
    (is (nil? (get-in (extract wrong (assoc options :label-mode "text")) [:prediction :total])))
    (is (nil? (get-in (extract wrong (assoc options :label-mode "hybrid")) [:prediction :total])))))

(deftest lexical-boundaries-and-longest-financial-phrases
  (doseq [printed ["SETTLED 25" "Subtotal 12.50" "Total quantity 12" "Totally 12.50"]]
    (is (nil? (get-in (extract (document (paragraph 1 printed))
                               {:label-mode "text" :label-rules label-rules}) [:prediction :total]))))
  (doseq [printed ["🧾 Grand total €12.50" "المجموع 12.50" "Total:12.50" "Total€12.50" "المجموع،12.50"]]
    (is (= "12.50" (get-in (extract (document (paragraph 1 printed))
                                    {:label-mode "text" :label-rules label-rules}) [:prediction :total])))))

(deftest amount-magnitude-is-only-a-bounded-hint
  (let [options {:conflict-policy "ranked-review"}
        input (document (paragraph 1 "Total 10.00" "Total" :total)
                        (paragraph 2 "Total 12.00" "Total" :total)
                        (paragraph 3 "Cash 50.00" "Cash" :cash))
        result (extract input options)]
    (is (= "12.00" (get-in result [:prediction :total])))
    (is (get-in result [:selection :total :conflict?]))
    (is (:requires-review? result))
    (is (= (:prediction result) (:prediction (extract (geometry-noise input) options)))))
  (let [input (document (paragraph 1 "Grand total €10.00" "Grand total" :grand-total)
                        (paragraph 2 "Total" "Total" :total)
                        (paragraph 3 "500.00"))]
    (is (= "10.00" (get-in (extract input {:conflict-policy "ranked-review"
                                            :label-mode "hybrid" :label-rules label-rules}) [:prediction :total]))))
  (let [input (document (paragraph 1 "Total -50.00" "Total" :total)
                        (paragraph 2 "Total -10.00" "Total" :total))
        result (extract input {:conflict-policy "ranked-review"})]
    (is (= "-10.00" (get-in result [:prediction :total])))
    (is (zero? (get-in result [:selection :total :selected :ranking-hints :positive-amount-magnitude]))))
  (let [input (document (paragraph 1 "Total -10.00" "Total" :total)
                        (paragraph 2 "Total 50.00" "Total" :total))]
    (is (nil? (get-in (extract input {:conflict-policy "ranked-review"}) [:prediction :total])))))

(deftest tag-consumption-does-not-depend-on-printed-language
  (doseq [label ["Total" "Gesamtbetrag" "المجموع" "合計"]]
    (is (= "12.50" (get-in (extract (document (paragraph 1 (str label " 12.50") label :total)))
                            [:prediction :total])))))

(deftest bounded-preceding-values-preserve-unknown-intervening-tokens
  (doseq [children [[(paragraph 1 "12.50") (paragraph 2 "Total" "Total" :total)]
                    [(paragraph 1 "12.50") (paragraph 2 "e") (paragraph 3 "Total" "Total" :total)]]]
    (let [result (extract (apply document children))]
      (is (= "12.50" (get-in result [:prediction :total])))
      (is (nil? (get-in result [:prediction :currency])))
      (is (= :preceding-sibling-value (get-in result [:evidence :total :relation])))
      (is (:requires-review? result))))
  (doseq [children [[(paragraph 1 "10.00") (paragraph 2 "12.50") (paragraph 3 "Total" "Total" :total)]
                    [(paragraph 1 "Tax" "Tax" :tax) (paragraph 2 "12.50") (paragraph 3 "Total" "Total" :total)]
                    [(paragraph 1 "12.50") (paragraph 2 "Cash" "Cash" :cash) (paragraph 3 "Total" "Total" :total)]]]
    (is (nil? (get-in (extract (apply document children)) [:prediction :total])))))

(deftest gross-value-in-provided-summary-row-remains-a-candidate
  (let [input (document
                (row 1 (paragraph 2 "Total" "Total" :total) (paragraph 3 "12.50"))
                (row 4 (paragraph 5 "Total 10.00" "Total" :total)
                     (paragraph 6 "2.50") (paragraph 7 "12.50")))
        result (extract input {:conflict-policy "ranked-review"})]
    (is (= "12.50" (get-in result [:prediction :total])))
    (is (get-in result [:selection :total :conflict?]))
    (is (:requires-review? result))
    (is (= #{"10.00" "12.50"} (set (map #(get-in % [:amount :decimal]) (get-in result [:candidates :total])))))))

(deftest unformatted-quantity-before-total-is-not-money-evidence
  (let [result (extract (document (paragraph 1 "4 Total"))
                        {:label-mode "text" :label-rules label-rules})]
    (is (nil? (get-in result [:prediction :total])))))

(deftest receipt-calendar-and-time-spacing-is-not-digit-repair
  (is (= "2018-07-15" (:value (first (temporal/dates "2018-07- 15")))))
  (is (empty? (money/candidates "2018-07- 15")))
  (is (empty? (temporal/times "14.27")))
  (let [result (extract (document (paragraph 1 "Date 2026-04-02 14.27" "Date" :date)))]
    (is (= "14:27" (get-in result [:prediction :time]))))
  (is (empty? (temporal/dates "2018-07- I5"))))

(deftest observed-meridiem-can-survive-unreadable-seconds
  (is (= "09:41" (:value (first (temporal/times "9:41:47A")))))
  (let [result (extract (document (paragraph 1 "2026-04-02 7:42:4? PM")
                                  (paragraph 2 "Drive order #3:00")))]
    (is (= "19:42" (get-in result [:prediction :time])))
    (is (get-in result [:selection :time :selected :unreadable-seconds?]))
    (is (some #(= :unreadable-seconds-retained-minute (:code %)) (:diagnostics result))))
  (is (empty? (temporal/times "7:42:4?")))
  (is (empty? (temporal/times "17:42:4? PM"))))

(deftest clock-label-punctuation-and-unambiguous-24hour-seconds
  (is (= "08:52" (:value (first (temporal/times "08:52 :وقت")))))
  (let [candidate (first (temporal/times "2017-06-14 18:38:4b"))]
    (is (= "18:38" (:value candidate)))
    (is (:unreadable-seconds? candidate)))
  (is (empty? (temporal/times "7:42:4b"))))

(deftest monetary-separator-spacing-requires-valid-financial-groups
  (doseq [[printed expected] [["281, 435" "281435"] ["88. 000" "88000"]
                              ["12, 50" "12.50"] ["1, 234.56" "1234.56"]]]
    (let [result (extract (document (paragraph 1 (str "Total " printed) "Total" :total)))]
      (is (= expected (get-in result [:prediction :total])) printed)))
  (is (get-in (first (money/candidates "281, 435")) [:amount :ambiguous-separator?]))
  (doseq [printed ["1, 2" "1, 234, 5" "2026-04- 02" "12: 30"]]
    (is (empty? (money/candidates printed)) printed)))

(deftest hybrid-agreement-is-a-hint-not-an-authority-override
  (let [input (document (paragraph 1 "Total 1.50" "Total" :total)
                        (paragraph 2 "Total 25.00"))
        result (extract input {:label-mode "hybrid" :label-rules label-rules
                               :conflict-policy "ranked-review"})]
    (is (= "25.00" (get-in result [:prediction :total])))
    (is (get-in result [:selection :total :conflict?]))
    (is (= 5 (get-in result [:selection :total :ranking-policy :agreement-maximum])))))

(deftest preceding-value-cannot-steal-a-rate-or-code-headings-number
  (doseq [heading ["Levy 10%" "PB1 (107)" "Rate [20]"]]
    (let [input (document (paragraph 1 heading) (paragraph 2 "10, 091")
                          (paragraph 3 "Total" "Total" :total)
                          (paragraph 4 "Cash" "Cash" :cash)
                          (paragraph 5 "unreadable"))]
      (is (nil? (get-in (extract input) [:prediction :total])) heading))))

(deftest transaction-timestamp-is-not-lost-before-an-order-number
  (is (= "09:37" (:value (first (temporal/times "09:37 03062 01 0002")))))
  (let [result (extract (document (paragraph 1 "2026-04-02 09:37 03062")
                                  (paragraph 2 "Time 09:38:34" "Time" :time)))]
    (is (= "09:37" (get-in result [:prediction :time])))))

(deftest meridiem-is-not-the-start-of-an-unrelated-word
  (doseq [[printed expected] [["12:30 After" "12:30"] ["12:30 A2" "12:30"]
                              ["12:30AM" "00:30"] ["12:30 AM" "00:30"]]]
    (is (= expected (:value (first (temporal/times printed)))) printed)))

(deftest approximate-grand-role-does-not-categorically-defeat-receipt-evidence
  (let [input (document (paragraph 1 "Green tea 5.97" "Green tea" :grand-total)
                        (paragraph 2 "Total 25.00" "Total" :total))]
    (doseq [mode ["marks" "text" "hybrid"]]
      (let [result (extract input {:label-mode mode :label-rules label-rules
                                   :conflict-policy "ranked-review"})]
        (is (= "25.00" (get-in result [:prediction :total])) mode))))
  (let [result (extract (document (paragraph 1 "Grand total €10.00" "Grand total" :grand-total)
                                  (paragraph 2 "Cash 500.00" "Cash" :cash)
                                  (paragraph 3 "Payment 500.00" "Payment" :payment))
                        {:conflict-policy "ranked-review"})]
    (is (= "10.00" (get-in result [:prediction :total])))))

(deftest zero-context-is-relative-and-refund-sign-is-preserved
  (let [result (extract (document (paragraph 1 "Discount 50.00" "Discount" :discount)
                                  (paragraph 2 "Total 0.00" "Total" :total))
                        {:conflict-policy "ranked-review"})]
    (is (= "0.00" (get-in result [:prediction :total])))
    (is (zero? (get-in result [:selection :total :selected :feature-scores :zero-context]))))
  (let [result (extract (document (paragraph 1 "Expires 0.00" "Expires" :grand-total)
                                  (paragraph 2 "Total 25.00" "Total" :total))
                        {:conflict-policy "ranked-review"})]
    (is (= "25.00" (get-in result [:prediction :total]))))
  (is (= "-15.00" (get-in (extract (document (paragraph 1 "Total -15.00" "Total" :total)))
                           [:prediction :total]))))

(deftest order-or-magnitude-alone-cannot-override-supported-grand-total
  (let [input (document (paragraph 1 "Grand total €10.00" "Grand total" :grand-total)
                        (paragraph 2 "Total 500.00" "Total" :total))]
    (doseq [ablation [{:logical-order 0} {:positive-magnitude 0}]]
      (is (= "10.00" (get-in (extract input {:label-mode "hybrid" :label-rules label-rules
                                               :conflict-policy "ranked-review" :total-weights ablation})
                              [:prediction :total]))))))

(deftest payment-fallback-does-not-treat-class-or-card-expiry-as-amounts
  (let [result (extract (document (paragraph 1 "Card class 1 amount €0.90" "Card" :payment)
                                  (paragraph 2 "Card expiry 1679" "Card" :payment))
                        {:conflict-policy "ranked-review"})]
    (is (= "0.90" (get-in result [:prediction :total])))
    (is (= #{"1" "1679"} (set (map :value-key (get-in result [:selection :total :rejected-payment-values]))))))
  (is (= "11" (get-in (extract (document (paragraph 1 "Paid €11" "Paid" :payment))) [:prediction :total])))
  (is (= "11" (get-in (extract (document (paragraph 1 "Total 11" "Total" :total))) [:prediction :total])))
  (is (= "-0.90" (get-in (extract (document (paragraph 1 "Paid -€0.90" "Paid" :payment))) [:prediction :total]))))

(deftest lexical-support-does-not-inherit-a-different-native-role
  (let [result (extract (document (paragraph 1 "Total 25.00" "Total" :grand-total))
                        {:label-mode "hybrid" :label-rules label-rules})
        selected (get-in result [:selection :total :selected])]
    (is (= [:total] (:lexical-role-support selected)))
    (is (= 5 (get-in selected [:feature-scores :lexical-label])))
    (is (zero? (get-in selected [:feature-scores :independent-label-agreement])))))

(deftest whole-value-currency-residue-is-case-insensitive-and-sign-preserving
  (doseq [[printed expected] [["Eur 44,50" "44.50"] ["EUR44,50" "44.50"]
                              ["eur44,50" "44.50"] ["eUr 44,50" "44.50"]
                              ["-Eur44,50" "-44.50"] ["Eur-44,50" "-44.50"]
                              ["-€0.90" "-0.90"] ["€-0.90" "-0.90"]]]
    (let [result (extract (document (paragraph 1 "Total" "Total" :total)
                                    (paragraph 2 printed)))]
      (is (= expected (get-in result [:prediction :total])) printed)
      (is (= "EUR" (get-in result [:prediction :currency])) printed)))
  (is (nil? (get-in (extract (document (paragraph 1 "Total" "Total" :total)
                                      (paragraph 2 "unknown44,50"))) [:prediction :total]))))
