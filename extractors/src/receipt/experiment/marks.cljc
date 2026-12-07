(ns receipt.experiment.marks
  (:require [clojure.string :as str]
            [receipt.experiment.decimal :as decimal]
            [receipt.experiment.labels :as labels]
            [receipt.experiment.money :as money]
            [receipt.experiment.temporal :as temporal]
            [receipt.experiment.text :as text]))

(def default-mark-roles
  {"receipt/grand-total" :grand-total
   "receipt/total" :total
   "receipt/subtotal" :subtotal
   "receipt/tax" :tax
   "receipt/discount" :discount
   "receipt/tip" :tip
   "receipt/cash" :cash
   "receipt/payment" :payment
   "receipt/change" :change
   "receipt/date" :date
   "receipt/due-date" :due-date
   "receipt/print-date" :print-date
   "receipt/time" :time
   "receipt/currency" :currency})

(def excluded-total-roles #{:subtotal :tax :discount :tip :cash :change :due-date :print-date})
(def excluded-role-order [:due-date :print-date :change :cash :tax :subtotal :discount :tip])
(def total-tiers {:grand-total 4 :total 3 :payment 1})
(def text-kinds #{"paragraph" "heading" "cell"})

(defn- node-atoms [node path context]
  (cond
    (and (contains? text-kinds (:kind node)) (string? (:text node)))
    [(merge context {:node-id (:id node)
                     :node-kind (:kind node)
                     :path path
                     :text (:text node)
                     :raw-marks (vec (:marks node))})]

    :else
    (vec (mapcat (fn [[i child]]
                   (node-atoms child (conj path :children i) context))
                 (map-indexed vector (:children node))))))

(defn document-units
  "Existing JSON semantic units in tree order. No HTML/geometry/dropped content."
  [document]
  (letfn [(walk [node path]
            (cond
              (= "row" (:kind node))
              [{:kind :row
                :node-id (:id node)
                :path path
                :container-path (vec (drop-last 2 path))
                :atoms (vec (mapcat (fn [[i cell]]
                                     (node-atoms cell (conj path :children i)
                                                 {:cell-index i :cell-id (:id cell)
                                                  :row-id (:id node)}))
                                   (map-indexed vector (:children node))))}]

              (and (contains? text-kinds (:kind node)) (string? (:text node)))
              [{:kind :text
                :node-id (:id node)
                :path path
                :container-path (vec (drop-last 2 path))
                :atoms (node-atoms node path {})}]

              :else
              (mapcat (fn [[i child]] (walk child (conj path :children i)))
                      (map-indexed vector (:children node)))))]
    (->> (walk (:body document) [:body])
         (filter #(some (comp not str/blank? :text) (:atoms %)))
         (map-indexed (fn [index unit]
                        (assoc unit :unit-index index
                               :atoms (mapv (fn [atom-index atom]
                                              (assoc atom :unit-index index :atom-index atom-index))
                                            (range) (:atoms unit)))))
         vec)))

(defn- valid-mark [atom roles mark]
  (when-let [role (some-> (get roles (:tag mark)) keyword)]
    (when-let [printed (text/scalar-slice (:text atom) (:start mark) (:length mark))]
      (when (pos? (:length mark))
        {:role role :roles #{role}
         :start (:start mark) :length (:length mark)
         :printed-label printed
         :node-id (:node-id atom) :path (:path atom)
         :recognitions [{:role role :tag (:tag mark) :source (:source mark)}]
         :tags [(:tag mark)] :sources [(:source mark)]}))))

(defn- combine-mark-roles [marks]
  (let [roles (set (map :role marks))
        positive (filter total-tiers roles)
        negative (first (filter roles excluded-role-order))
        role (cond
               (and (seq positive) negative) :conflict
               negative negative
               (seq positive) (apply max-key total-tiers positive)
               (contains? roles :date) :date
               (contains? roles :time) :time
               :else (:role (first marks)))]
    (assoc (first marks) :role role :roles (vec (sort roles))
           :recognitions (vec (distinct (mapcat :recognitions marks)))
           :tags (vec (distinct (mapcat :tags marks)))
           :sources (vec (distinct (mapcat :sources marks))))))

(defn- decorate-atom [atom options]
  (let [roles (merge default-mark-roles (:mark-roles options))
        mode (some-> (or (:label-mode options) "marks") name)
        raw (case mode
              "text" (labels/lexical-marks (:text atom) (:label-rules options))
              "hybrid" (concat (:raw-marks atom)
                               (labels/lexical-marks (:text atom) (:label-rules options)))
              "marks" (:raw-marks atom)
              [])
        groups (reduce (fn [groups mark]
                         (let [previous (peek groups)]
                           (cond
                             (and previous
                                  (< (:start mark)
                                     (apply max (map #(+ (:start %) (:length %)) previous))))
                             (conj (pop groups) (conj previous mark))
                             :else (conj groups [mark]))))
                       [] (sort-by :start (keep #(valid-mark atom roles %) raw)))
        marks (->> groups
                   (map (fn [group]
                          (let [start (apply min (map :start group))
                                end (apply max (map #(+ (:start %) (:length %)) group))]
                            (assoc (combine-mark-roles group)
                                   :start start :length (- end start)
                                   :printed-label (text/scalar-slice (:text atom) start (- end start))))))
                   (sort-by (juxt :start :length))
                   vec)
        fields (mapv (fn [i mark]
                       (assoc mark :value-start (+ (:start mark) (:length mark))
                              :value-end (or (:start (get marks (inc i)))
                                             (text/scalar-count (:text atom)))))
                     (range) marks)]
    (assoc atom :fields fields
           :money (money/candidates (:text atom) options)
           :dates (temporal/dates (:text atom) options)
           :times (temporal/times (:text atom)
                                  {:allow-dot-time? (boolean
                                                     (or (seq (temporal/dates (:text atom) options))
                                                         (some #(= :time (:role %)) fields)))}))))

(defn- in-field? [candidate field]
  (and (<= (:value-start field) (:start candidate))
       (<= (+ (:start candidate) (:length candidate)) (:value-end field))))

(defn- containing-field [candidate atom]
  (first (filter #(in-field? candidate %) (:fields atom))))

(defn- source [unit atom candidate relation field]
  {:unit-index (:unit-index unit)
   :atom-index (:atom-index atom)
   :node-id (:node-id atom)
   :path (:path atom)
   :row-id (:row-id atom)
   :cell-id (:cell-id atom)
   :cell-index (:cell-index atom)
   :span (select-keys candidate [:start :length])
   :raw (:raw candidate)
   :relation relation
   :label (when field (select-keys field [:node-id :path :role :roles :tags :sources :recognitions :start :length :printed-label]))})

(defn- money-value-only? [atom]
  (and (= 1 (count (:money atom)))
       (empty? (:dates atom)) (empty? (:times atom))
       (empty? (:fields atom))
       (let [value (first (:money atom))
             raw (:text atom)
             before (or (text/scalar-slice raw 0 (:start value)) "")
             end (+ (:start value) (:length value))
             after (or (text/scalar-slice raw end (- (text/scalar-count raw) end)) "")
             residue (reduce (fn [s {token :text}]
                               (str/replace s (str/lower-case token) ""))
                             (str/lower-case (str before after)) money/currency-aliases)
             residue (if (= "-" (:prefix-sign value))
                       (str/replace residue #"^\s*-\s*" "")
                       residue)]
         (boolean (re-matches #"[\s.,:;()]*" residue)))))

(defn- own-money [atom field]
  (let [after (filter #(in-field? % field) (:money atom))]
    (cond
      (seq after)
      (mapv #(assoc % :association :same-node :relation-rank 3) after)

      :else
      (let [before (filter (fn [candidate]
                             (let [end (+ (:start candidate) (:length candidate))
                                   gap (when (<= end (:start field))
                                         (text/scalar-slice (:text atom) end (- (:start field) end)))]
                               (and gap (re-matches #"[\s:;]*" gap))))
                           (:money atom))]
        (mapv #(assoc % :association :value-before-label :relation-rank 2) before)))))

(defn- row-money [unit atom]
  (when (= :row (:kind unit))
    (let [right (->> (:atoms unit)
                     (filter #(< (:atom-index atom) (:atom-index %)))
                     (take-while #(empty? (:fields %))))
          values (filter money-value-only? right)]
      ;; Rightmost supplied financial value in an explicit semantic row. No
      ;; physical columns are inferred and no amounts are taken from other rows.
      (when-let [rightmost (last values)]
        [(assoc (first (:money rightmost)) :association :same-row-right
                :relation-rank 3 :value-atom rightmost)]))))

(defn- preceding-money [units unit]
  (when (= :text (:kind unit))
    (let [previous (get units (dec (:unit-index unit)))
          earlier (get units (- (:unit-index unit) 2))
          one-atom (fn [u] (when (= 1 (count (:atoms u))) (first (:atoms u))))
          previous-atom (one-atom previous)
          marker? (and previous-atom (empty? (:fields previous-atom))
                       (empty? (:money previous-atom))
                       (re-matches #"[^\s0-9]{1,3}" (str/trim (:text previous-atom))))
          value-unit (if marker? earlier previous)
          value-atom (one-atom value-unit)
          before-value (when value-unit (get units (dec (:unit-index value-unit))))
          before-atom (one-atom before-value)]
      (when (and value-unit value-atom (= :text (:kind value-unit))
                 (= (:container-path unit) (:container-path value-unit))
                 (or (not marker?) (= (:container-path unit) (:container-path previous)))
                 (money-value-only? value-atom)
                 ;; Do not consume a value already following another label or
                 ;; select one value from a bare-value run.
                 (not (and before-atom
                           (or (money-value-only? before-atom)
                               (seq (:fields before-atom))
                               ;; A rate/quantity/code heading is competing
                               ;; ownership even when no semantic tag exists.
                               ;; This uses numeric syntax, not hidden label
                               ;; keywords in the marks-only mode.
                               (re-find #"[%٪]|(?:\(|\[)\s*[0-9]+(?:[.,][0-9]+)?\s*(?:\)|\])"
                                        (text/normalize-digits (:text before-atom)))))))
        [(assoc (first (:money value-atom)) :association :preceding-sibling-value
                :relation-rank 1 :value-atom value-atom :value-unit value-unit
                :intervening-token (when marker? (:text previous-atom)))]))))

(defn- following-money [units unit]
  (when (= :text (:kind unit))
    (let [next-unit (get units (inc (:unit-index unit)))
          following-unit (get units (+ 2 (:unit-index unit)))
          next-atom (when (= 1 (count (:atoms next-unit))) (first (:atoms next-unit)))
          following-atom (when (= 1 (count (:atoms following-unit))) (first (:atoms following-unit)))]
      (when (and next-unit (= :text (:kind next-unit))
                 (= (:container-path unit) (:container-path next-unit))
                 next-atom (money-value-only? next-atom)
                 ;; A run of several bare values after several labels provides
                 ;; no unique pairing. Leave it unresolved instead of guessing.
                 (not (and following-atom
                           (= (:container-path unit) (:container-path following-unit))
                           (money-value-only? following-atom))))
        [(assoc (first (:money next-atom)) :association :following-sibling-value
                :relation-rank 1 :value-atom next-atom :value-unit next-unit)]))))

(defn- total-candidates [units]
  (vec
    (mapcat
      (fn [unit]
        (mapcat
          (fn [atom]
            (mapcat
              (fn [field]
                (when-let [tier (get total-tiers (:role field))]
                  (let [own (own-money atom field)
                        row (row-money unit atom)
                        following (following-money units unit)
                        values (or (seq (concat own row)) (seq following)
                                   (seq (preceding-money units unit)))
                        quantity? (and (not= :row (:kind unit))
                                       (empty? (filter #(in-field? % field) (:money atom)))
                                       (every? #(and (= :value-before-label (:association %))
                                                     (not (:formatted? %))
                                                     (nil? (:currency-evidence %))) own))]
                    (mapv (fn [candidate]
                            (let [value-atom (or (:value-atom candidate) atom)
                                  value-unit (or (:value-unit candidate) unit)
                                  quality (+ (if (:currency-evidence candidate) 2 0)
                                             (if (:formatted? candidate) 1 0))
                                  lexical-roles (set (map :role (filter #(= "lexical" (:source %)) (:recognitions field))))
                                  native-roles (set (map :role (filter #(not= "lexical" (:source %)) (:recognitions field))))
                                  agreement? (and (contains? lexical-roles (:role field))
                                                  (contains? native-roles (:role field)))]
                              (assoc (dissoc candidate :value-atom :value-unit) :role (:role field)
                                     :rank [tier (:relation-rank candidate) quality]
                                     :label-agreement? (boolean agreement?)
                                     :lexical-role-support (vec (sort lexical-roles))
                                     :unit-index (:unit-index value-unit)
                                     :source (source value-unit value-atom candidate
                                                     (:association candidate) field))))
                          (when-not (and (seq own) quantity?) values)))))
              (:fields atom)))
          (:atoms unit)))
      units)))

(def default-total-weights
  {:role-prior {:grand-total 30 :total 20 :payment 5}
   :same-node-row 20 :value-before-label 10 :weak-flow 0
   :formatted-money 5 :explicit-currency 10
   :logical-order 20 :positive-magnitude 15
   :lexical-grand-total 15 :lexical-label 5 :label-agreement 5
   :zero-with-positive-alternative -20 :minimum-margin 10})

(defn- select-total [candidates options unit-count]
  (let [weights (update (merge default-total-weights (:total-weights options))
                        :role-prior #(merge (:role-prior default-total-weights) %))
        primary (filter #(contains? #{:grand-total :total} (:role %)) candidates)
        payment-values (filter #(or (:formatted? %) (:currency-evidence %)) candidates)
        rejected-payment (filter #(and (= :payment (:role %))
                                       (not (:formatted? %)) (nil? (:currency-evidence %))) candidates)
        eligible (vec (if (seq primary) primary payment-values))
        peers (vals (reduce (fn [values candidate] (assoc values (:value-key candidate) candidate)) {} eligible))
        positive-peers (filter #(and (= 1 (get-in % [:amount :sign]))
                                     (not= "0" (get-in % [:amount :coefficient]))) peers)
        last-index (max 1 (dec unit-count))
        scored (mapv
                 (fn [candidate]
                   (let [positive? (and (= 1 (get-in candidate [:amount :sign]))
                                        (not= "0" (get-in candidate [:amount :coefficient])))
                         smaller (if positive?
                                   (count (filter #(neg? (decimal/compare-amounts (:amount %) (:amount candidate))) positive-peers))
                                   0)
                         lexical? (seq (:lexical-role-support candidate))
                         components {:semantic-role (get-in weights [:role-prior (:role candidate)] 0)
                                     :association (cond
                                                    (>= (:relation-rank candidate) 3) (:same-node-row weights)
                                                    (= (:relation-rank candidate) 2) (:value-before-label weights)
                                                    :else (:weak-flow weights))
                                     :formatted-money (if (:formatted? candidate) (:formatted-money weights) 0)
                                     :explicit-currency (if (:currency-evidence candidate) (:explicit-currency weights) 0)
                                     :logical-order (quot (* (:logical-order weights) (:unit-index candidate)) last-index)
                                     :positive-amount-magnitude (quot (* (:positive-magnitude weights) smaller)
                                                                       (max 1 (dec (count positive-peers))))
                                     :lexical-label (cond
                                                      (not lexical?) 0
                                                      (some #{:grand-total} (:lexical-role-support candidate)) (:lexical-grand-total weights)
                                                      :else (:lexical-label weights))
                                     :independent-label-agreement (if (:label-agreement? candidate) (:label-agreement weights) 0)
                                     :zero-context (if (and (= "0" (get-in candidate [:amount :coefficient]))
                                                            (seq positive-peers))
                                                     (:zero-with-positive-alternative weights) 0)}]
                     (assoc candidate :feature-scores components :selection-score (reduce + (vals components))
                            :ranking-hints (select-keys components [:logical-order :positive-amount-magnitude
                                                                   :independent-label-agreement]))))
                 eligible)
        ranked (sort-by (juxt :selection-score :unit-index :start) scored)
        best (last ranked)
        values (set (map :value-key scored))
        conflict? (> (count values) 1)
        runner-up (last (remove #(= (:value-key best) (:value-key %)) ranked))
        margin (- (or (:selection-score best) 0) (or (:selection-score runner-up) 0))
        policy (some-> (:conflict-policy options) name)
        signs (set (map #(get-in % [:amount :sign]) scored))
        ranked-choice? (and (= "ranked-review" policy) (>= margin (:minimum-margin weights)) (= 1 (count signs)))
        abstain? (and conflict? (not (or (= "choose-later" policy) ranked-choice?)))
        selected (when-not abstain?
                   (if (and conflict? (= "choose-later" policy))
                     (last (sort-by (juxt :unit-index :start) scored))
                     best))
        separator? (boolean (get-in selected [:amount :ambiguous-separator?]))
        scale (+ (apply max (vals (:role-prior weights))) (:same-node-row weights)
                 (:formatted-money weights) (:explicit-currency weights) (:logical-order weights)
                 (:positive-magnitude weights) (:lexical-grand-total weights) (:label-agreement weights))]
    {:selected selected :candidate best :conflict? conflict?
     :abstained? (or abstain? (nil? selected))
     :requires-review? (boolean (or (nil? selected) conflict? separator?
                                   (and selected (not (:formatted? selected)) (nil? (:currency-evidence selected)))
                                   (= :payment (:role selected))
                                   (contains? #{:following-sibling-value :preceding-sibling-value} (:association selected))))
     :confidence {:kind :heuristic :score (max 0 (or (:selection-score selected) 0)) :scale scale}
     :ranking-policy {:kind :bounded-additive-evidence :weights weights
                      :payment-fallback-only true :agreement-maximum (:label-agreement weights)
                      :conflict-margin margin :required-margin (:minimum-margin weights)}
     :rejected-payment-values (mapv #(assoc % :rejection :unformatted-payment-identifier) rejected-payment)
     :alternatives scored}))

(defn- temporal-context [unit atom candidate]
  (or (containing-field candidate atom)
      (when (and (= :row (:kind unit)) (empty? (:fields atom)))
        (->> (:atoms unit)
             (filter #(< (:atom-index %) (:atom-index atom)))
             (keep #(last (:fields %)))
             last))))

(defn- temporal-candidates [units field]
  (vec
    (mapcat
      (fn [unit]
        (mapcat
          (fn [atom]
            (keep
              (fn [candidate]
                (let [context (temporal-context unit atom candidate)
                      role (:role context)
                      excluded? (contains? #{:due-date :print-date :conflict} role)
                      preferred? (or (= role field) (some #{field} (:roles context))
                                     (and (= field :time) (seq (:dates atom))))]
                  (when-not excluded?
                    (assoc candidate :role role :unit-index (:unit-index unit)
                           :rank (cond
                                   (and (= field :time) (seq (:dates atom))) 3
                                   preferred? 2
                                   :else 1)
                           :source (source unit atom candidate
                                           (cond
                                             (nil? context) :unlabelled-temporal-value
                                             (= (:node-id context) (:node-id atom)) :same-node
                                             :else :same-row-right)
                                           context)))))
              (get atom (if (= field :date) :dates :times))))
          (:atoms unit)))
      units)))

(defn- select-temporal [candidates]
  (let [with-values (filter :value candidates)
        highest (when (seq with-values) (apply max (map :rank with-values)))
        best (filter #(= highest (:rank %)) with-values)
        ;; Receipt temporal fields often repeat across pages. Equal values are
        ;; consistent; distinct equally authoritative values remain ambiguous.
        values (set (map :value best))
        conflict? (> (count values) 1)
        selected (when (= 1 (count values)) (first (sort-by (juxt :unit-index :start) best)))]
    {:selected selected :conflict? conflict?
     :abstained? (nil? selected)
     :requires-review? (boolean (or conflict? (some :ambiguous? candidates)
                                   (:unreadable-seconds? selected)
                                   (and selected (< (:rank selected) 2))))
     :alternatives (vec candidates)}))

(defn- classify-category [units type-keywords]
  (let [dictionary (reduce-kv
                     (fn [dictionary category keywords]
                       (reduce (fn [d token] (update d (str/lower-case token) (fnil conj #{}) category))
                               dictionary keywords))
                     {} (or type-keywords {}))
        result (reduce
                 (fn [scores unit]
                   (reduce
                     (fn [scores atom]
                       (reduce
                         (fn [scores token]
                           (reduce (fn [scores category]
                                     (-> scores
                                         (update-in [category :score] (fnil inc 0))
                                         (update-in [category :keywords token] (fnil inc 0))))
                                   scores (get dictionary token)))
                         scores (map str/lower-case (str/split (:text atom) #"\s+"))))
                     scores (:atoms unit)))
                 {} units)
        category-name (fn [value] (if (keyword? value) (subs (str value) 1) (str value)))
        result (into {} (map (fn [[category value]] [(category-name category) value]) result))
        ordered (sort-by (fn [[category value]] [(- (:score value)) category]) result)]
    {:category (ffirst ordered) :scores result :policy :exact-whitespace-tokens-unweighted}))

(defn- select-currency [units amount options]
  (let [evidence (vec (mapcat (fn [unit]
                              (mapcat (fn [atom]
                                        (map #(assoc % :node-id (:node-id atom))
                                             (money/currencies (:text atom))))
                                      (:atoms unit))) units))
        codes (set (keep :code evidence))
        configured (get-in options [:currency-context :code])
        code (or (:currency amount) (when (= 1 (count codes)) (first codes)) configured)
        printed (or (:currency-symbol amount)
                    (when (= 1 (count codes)) (:text (first (filter #(= code (:code %)) evidence)))))]
    {:code code :symbol printed :evidence evidence
     :conflict? (> (count codes) 1)
     :configured? (boolean (and configured (nil? (:currency amount)) (empty? codes)))}))

(defn extract-receipt
  "Pure JSON-model consumer. Input keys are keywordized by an external decoder.
   Financial marks are embedded node :marks; no HTML or native work occurs here."
  ([document] (extract-receipt document {}))
  ([document options]
   (let [units (mapv (fn [unit] (update unit :atoms #(mapv (fn [atom] (decorate-atom atom options)) %)))
                     (document-units document))
         totals (total-candidates units)
         total (select-total totals options (count units))
         date-candidates (temporal-candidates units :date)
         time-candidates (temporal-candidates units :time)
         date (select-temporal date-candidates)
         time (select-temporal time-candidates)
         amount (:selected total)
         currency (select-currency units amount options)
         category (classify-category units (:type-keywords options))
         issues (cond-> []
                  (empty? units) (conj {:code :no-body-text})
                  (empty? totals) (conj {:code :no-associated-total-mark})
                  (:conflict? total) (conj {:code :conflicting-total-values})
                  (get-in amount [:amount :ambiguous-separator?])
                  (conj {:code :ambiguous-number-separator})
                  (:conflict? date) (conj {:code :conflicting-receipt-dates})
                  (and (nil? (:selected date)) (some :ambiguous? date-candidates))
                  (conj {:code :ambiguous-numeric-date})
                  (:conflict? time) (conj {:code :conflicting-receipt-times})
                  (get-in time [:selected :unreadable-seconds?])
                  (conj {:code :unreadable-seconds-retained-minute})
                  (:conflict? currency) (conj {:code :conflicting-currency-evidence}))]
     {:prediction {:total (get-in amount [:amount :decimal])
                   :date (get-in date [:selected :value])
                   :time (get-in time [:selected :value])
                   :currency (:code currency)
                   :currency-symbol (:symbol currency)
                   :category (:category category)}
      :amount (:amount amount)
      :selection {:total total :date date :time time :currency currency :category category}
      :candidates {:total totals :date date-candidates :time time-candidates}
      :evidence {:total (:source amount)
                 :date (get-in date [:selected :source])
                 :time (get-in time [:selected :source])}
      :confidence (:confidence total)
      :requires-review? (boolean (or (:requires-review? total)
                                    (:requires-review? date)
                                    (:requires-review? time)
                                    (:conflict? currency)))
      :diagnostics issues
      :policy {:format :decoded-emon-json-with-label-marks
               :version 3 :label-mode (or (:label-mode options) "marks") :geometry-scoring false
               :money-representation :exact-decimal-string-coefficient-scale}})))
