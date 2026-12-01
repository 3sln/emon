#!/usr/bin/env bb
;; Every host defines the default pack mirrors the same way (D933): the strings of release/packs/hosting.edn appear in each host's pack file.   bb packs-hosting
(require '[clojure.edn :as edn] '[clojure.string :as str] '[babashka.fs :as fs])
(def mirrors (:mirrors (edn/read-string (slurp "release/packs/hosting.edn"))))
(def files ["host/rust/src/packs.rs" "host/go/packs.go" "host/java/emon/api/Packs.java" "host/csharp/Emon/Api/Packs.cs" "host/js/src/packs.js" "host/dart/emon_core/lib/src/packs.dart"])
(def bad (for [f files :let [text (slurp f)] m mirrors :when (not (str/includes? text (str "\"" m "\""))) :when (not (str/includes? text (str "'" m "'")))] (str f " lacks " m)))
(if (seq bad)
  (do (doseq [b bad] (println "FAIL" b)) (System/exit 1))
  (println "ok   every host names the same default pack mirrors (release/packs/hosting.edn)"))
