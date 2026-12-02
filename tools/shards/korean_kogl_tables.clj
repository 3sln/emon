#!/usr/bin/env bb
;; Build (or verify) the korean-kogl-tables corpus shard from its pins (D936).
;;
;;     bb tools/shards/korean_kogl_tables.clj [--corpus DIR] [--pins]     (--pins: print the pins of the selection instead of verifying; maintainer operation)
;;
;; Source: schift-io/KoOCR-Bench at a pinned Hugging Face revision, slice `tables` (korea.kr policy-briefing attachments, KOGL Type 1). The benchmark card's own licence is `other`
;; (evaluation only) and is not relied on: each page's own licence is KOGL Type 1 (attribution), recorded in the shard's LICENSE.md. The page images are fetched by revision and
;; verified against test/corpus/korean-kogl-tables.edn (SHA-256 of the manifest, of each image and of each ground-truth text). Nothing is accepted unverified.
;; The ground truth of a page is the text of its HWPX table grid, row by row, cells joined by a space, empty cells dropped.
(require '[babashka.fs :as fs] '[babashka.http-client :as http] '[cheshire.core :as json] '[clojure.edn :as edn] '[clojure.string :as str])
(import '[java.security MessageDigest])

(def args (vec *command-line-args*))
(defn opt [f d] (or (second (drop-while #(not= f %) args)) d))
(def pins (edn/read-string (slurp "test/corpus/korean-kogl-tables.edn")))
(def corpus (opt "--corpus" "corpus"))
(def sdir (str corpus "/multilingual/korean-kogl-tables"))
(defn sha [^bytes b] (apply str (map #(format "%02x" (bit-and % 0xff)) (.digest (MessageDigest/getInstance "SHA-256") b))))
(defn url [path] (str "https://huggingface.co/datasets/" (:repo pins) "/resolve/" (:rev pins) "/" path))
(defn get-bytes [path] (:body (http/get (url path) {:as :bytes})))
(defn die [& m] (binding [*out* *err*] (println "korean-kogl-tables:" (apply str m))) (System/exit 1))

(defn gold-text [truth]
  (str (str/join "\n" (remove str/blank? (for [row (:rows truth)]
                                           (str/join " " (remove str/blank? (map #(str/trim (str/replace (:text %) "\n" " ")) row)))))) "\n"))

(let [mb (get-bytes "manifest.jsonl")
      _ (when (not= (sha mb) (:manifest-sha256 pins)) (die "manifest.jsonl does not match its pin"))
      rows (into {} (map (fn [l] (let [r (json/parse-string l true)] [(str/replace (:id r) "/" "__") r]))) (str/split-lines (String. ^bytes mb "UTF-8")))]
  (fs/create-dirs (str sdir "/images")) (fs/create-dirs (str sdir "/gold"))
  (doseq [{:keys [id image-sha256 gold-sha256]} (:pages pins)]
    (let [r (or (get rows id) (die "no manifest row for " id))
          img (str sdir "/images/" id ".png")
          gold (gold-text (:truth r))
          _ (when (not= (sha (.getBytes ^String gold "UTF-8")) gold-sha256) (die "ground truth of " id " does not match its pin"))
          bytes (if (and (fs/exists? img) (= (sha (fs/read-all-bytes img)) image-sha256)) nil (get-bytes (:image r)))]
      (when bytes
        (when (not= (sha bytes) image-sha256) (die "image of " id " does not match its pin"))
        (spit img "" ) (fs/write-bytes img bytes))
      (spit (str sdir "/gold/" id ".txt") gold)
      (println "verified" id)))
  (spit (str sdir "/LICENSE.md") (:license-text pins))
  (println "korean-kogl-tables verified:" (count (:pages pins)) "pages"))
