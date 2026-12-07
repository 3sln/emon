(ns receipt.experiment.test-runner
  (:require #?(:clj [clojure.test :as test]
               :cljs [cljs.test :as test :include-macros true])
            [receipt.experiment.marks-test]))

(defn -main [& _]
  #?(:clj
     (let [summary (test/run-tests 'receipt.experiment.marks-test)]
       (when (pos? (+ (:fail summary) (:error summary)))
         (throw (ex-info "Receipt contract tests failed" summary)))
       summary)
     :cljs
     (test/run-tests 'receipt.experiment.marks-test)))
