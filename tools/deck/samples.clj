#!/usr/bin/env bb
;; THE FINANCIAL-MARKS DEMO'S SYNTHETIC DOCUMENTS.   tools/deck/samples.clj   (bb deck-samples)
;;
;;     bb deck-samples        needs Chrome or Chromium ($CHROME, or the usual install paths)
;;
;; Reads tools/deck/financial-samples.edn, writes each document as HTML to .cache/deck/financial-src/ and prints it with headless Chrome to
;; deck/samples/financial/ID.pdf, then writes deck/samples/financial/catalog.json (id, lang, kind, title, file, expect). The PDFs are born-digital, so emon reads
;; their text layer and the demo needs neither pdfium nor OCR. They are COMMITTED, so neither CI nor `bb deck` needs Chrome; rerun this after editing the EDN.
;; The output depends on the system's fonts (CJK: Hiragino and PingFang on macOS, Noto CJK elsewhere).
(require '[babashka.fs :as fs]
         '[babashka.process :refer [process]]
         '[cheshire.core :as json]
         '[clojure.edn :as edn]
         '[clojure.string :as str])

(defn die [& m] (println "FAIL" (apply str m)) (System/exit 1))
(def docs (edn/read-string (slurp "tools/deck/financial-samples.edn")))
(def out "deck/samples/financial")
(def src ".cache/deck/financial-src")

(def font {"ja" "\"Hiragino Sans\", \"Hiragino Kaku Gothic ProN\", \"Noto Sans CJK JP\", sans-serif"
           "zh" "\"PingFang SC\", \"Hiragino Sans GB\", \"Noto Sans CJK SC\", sans-serif"})
(defn esc [s] (-> (str s) (str/replace "&" "&amp;") (str/replace "<" "&lt;")))

(defn rows [pairs cls]
  (str "<table class=\"sum " cls "\">"
       (apply str (for [[k v b] pairs] (str "<tr" (when b " class=\"b\"") "><td>" (esc k) "</td><td class=\"n\">" (esc v) "</td></tr>")))
       "</table>"))
(defn items [head lst]
  (str "<table class=\"items\"><thead><tr>"
       (apply str (map-indexed (fn [i h] (str "<th" (when (pos? i) " class=\"n\"") ">" (esc h) "</th>")) head))
       "</tr></thead><tbody>"
       (apply str (for [r lst] (str "<tr>" (apply str (map-indexed (fn [i c] (str "<td" (when (pos? i) " class=\"n\"") ">" (esc c) "</td>")) r)) "</tr>")))
       "</tbody></table>"))
(defn part [p]
  (cond (string? p) p
        (= :rows (first p)) (rows (nth p 1) (nth p 2 ""))
        (= :items (first p)) (items (nth p 1) (nth p 2))
        :else (die "unknown body part " (pr-str p))))

(defn css [lang kind]
  (let [r (= kind :receipt)]
    (str "@page { size: " (if r "80mm 210mm" "A4") "; margin: " (if r "6mm" "18mm") "; }\n"
         "body { font-family: " (get font lang "Helvetica, Arial, sans-serif") "; font-size: " (if r "9.5pt" "10.5pt") "; color: #111; margin: 0; }\n"
         "h1 { font-size: " (if r "13pt" "20pt") "; margin: 0 0 4pt; }\n"
         "h2 { font-size: 11pt; margin: 14pt 0 4pt; } p { margin: 2pt 0; } .center { text-align: center; }\n"
         "table { border-collapse: collapse; width: 100%; margin: 8pt 0; }\n"
         ".items th { text-align: left; border-bottom: 1px solid #444; padding: 3pt 4pt; } .items td { padding: 3pt 4pt; border-bottom: 1px solid #ddd; }\n"
         ".sum { width: " (if r "100%" "46%") "; margin-left: auto; } .sum td { padding: 2pt 4pt; } .sum tr.b td { font-weight: bold; border-top: 1px solid #111; }\n"
         ".n { text-align: right; white-space: nowrap; } .cols { display: flex; justify-content: space-between; gap: 24pt; } .meta td { padding: 1pt 6pt 1pt 0; }\n"
         ".fine { font-size: 7.5pt; color: #555; margin-top: 14pt; } hr { border: 0; border-top: 1px dashed #555; margin: 6pt 0; }\n")))

(defn page [{:keys [lang kind body notice]}]
  (str "<!doctype html><html lang=\"" lang "\"><head><meta charset=\"utf-8\"><style>" (css lang kind) "</style></head><body>"
       (apply str (map part body)) "<p class=\"fine\">" (esc notice) "</p></body></html>"))

(def chrome
  (or (first (filter #(and % (fs/exists? %))
                     [(System/getenv "CHROME") "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "/Applications/Chromium.app/Contents/MacOS/Chromium"
                      "/usr/bin/google-chrome" "/usr/bin/google-chrome-stable" "/usr/bin/chromium" "/usr/bin/chromium-browser"]))
      (die "Chrome or Chromium is needed (set $CHROME)")))

(fs/delete-tree src)
(fs/create-dirs src)
(fs/create-dirs out)
(doseq [{:keys [id] :as d} docs]
  (let [html (str (fs/absolutize (str src "/" id ".html")))
        pdf (str (fs/absolutize (str out "/" id ".pdf")))]
    (spit html (page d))
    (let [r @(process {:out :string :err :string} chrome "--headless" "--disable-gpu" "--no-pdf-header-footer" (str "--print-to-pdf=" pdf) (str "file://" html))]
      (when-not (zero? (:exit r)) (die "printing " id " failed: " (:err r))))
    (println "  ok  " (str out "/" id ".pdf"))))
(spit (str out "/catalog.json")
      (str (json/generate-string (for [{:keys [id lang kind title expect]} docs] {:id id :lang lang :kind (name kind) :title title :file (str id ".pdf") :expect expect}) {:pretty true}) "\n"))
(println (str "  ok   " (count docs) " documents and " out "/catalog.json"))
