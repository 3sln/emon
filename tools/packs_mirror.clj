#!/usr/bin/env bb
;; The pack mirrors (P13.17, D934): populate and check the two places a default download reads, from release/packs/hosting.edn.
;;   R2 `https://emon-packs.3sln.com/sha256/<hex>`   the primary, content addressed: the key is the SHA-256 of the bytes; immutable, never overwritten
;;   GitHub release `packs` of 3sln/emon              the fallback and the place to download by hand: assets `{id}@{rev}-{file}`, SHA256SUMS, packs.json
;; Every byte uploaded was first checked against the catalogue's (or the reduced-ORT pin file's) sha256 and size. A pin is never bypassed.
;;
;;   bb packs verify-mirrors [--pack ID]...        download every catalogue file from BOTH mirrors, check sha256 and size (network). Exit 1 on any miss.
;;   bb packs upload [--backend wrangler|s3] [--third-party] [--pack ID]...
;;                                                  fetch each file from its pinned upstream into $EMON_SCRATCH/packsmirror, verify, and put it at R2 sha256/<hex> unless
;;                                                  that key exists. `wrangler` (default) uses the logged-in wrangler; `s3` uses an S3-compatible endpoint from the environment
;;                                                  (EMON_R2_ENDPOINT, EMON_R2_ACCESS_KEY_ID, EMON_R2_SECRET_ACCESS_KEY; for CI). --third-party adds the reduced-ORT archives
;;                                                  of tools/ppocr/ort-reduced.edn (D932).
;;   bb packs release [--notes FILE]                create (or complete) the `packs` GitHub release and upload every asset not already there (gh).
;; NOT a gate: it needs the network and credentials.
(require '[babashka.fs :as fs]
         '[babashka.process :refer [shell process]]
         '[clojure.edn :as edn]
         '[clojure.string :as str])
(import '[java.security MessageDigest])

(def bucket "emon-packs")
(def r2-base (first (:mirrors (edn/read-string (slurp "release/packs/hosting.edn")))))
(def gh-repo "3sln/emon")
(def cache-control "public, max-age=31536000, immutable")
(def scratch (str (or (System/getenv "EMON_SCRATCH") ".cache/scratch") "/packsmirror"))

(defn die [& m] (println "  FAIL" (apply str m)) (System/exit 1))
(defn sha-file [f]
  (let [md (MessageDigest/getInstance "SHA-256") buf (byte-array 1048576)]
    (with-open [in (java.io.FileInputStream. (str f))]
      (loop [] (let [n (.read in buf)] (when (pos? n) (.update md buf 0 n) (recur)))))
    (apply str (map #(format "%02x" (bit-and % 255)) (.digest md)))))
(defn ok-file? [f sha bytes] (and (fs/regular-file? f) (= bytes (fs/size f)) (= sha (sha-file f))))

(defn catalogue-files
  "Every catalogue pack file: {:pack :rev :name :sha256 :bytes :url :asset}."
  []
  (for [p (:packs (edn/read-string (slurp "release/packs/packs.edn"))), f (:files p)]
    {:pack (:id p) :rev (:rev p) :name (:name f) :sha256 (:sha256 f) :bytes (:bytes f)
     :asset (str (:id p) "@" (:rev p) "-" (:name f))
     :url (or (get-in p [:upstream :url])
              (when (= "tesseract-ocr/tessdata_fast" (get-in p [:upstream :repo]))
                (str "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/" (get-in p [:upstream :revision]) "/" (:name f))))}))

(defn third-party-files []
  (let [pins (edn/read-string (slurp "tools/ppocr/ort-reduced.edn"))]
    (for [{:keys [file url bytes sha256]} (cons (:source pins) (:deps pins))]
      {:pack "ort-reduced" :name file :sha256 sha256 :bytes bytes :url url})))

(defn local-path [{:keys [sha256]}] (str scratch "/" sha256))

(defn curl! [out url]
  (shell {:shutdown nil} "curl" "--fail" "--location" "--silent" "--show-error" "--retry" "3" "--connect-timeout" "30" "--max-time" "1800" "--output" (str out) url))

(defn fetch-verified!
  "The file's bytes in the scratch directory, from the pinned upstream; checked against the pin. Throws (and keeps nothing) on a mismatch."
  [{:keys [sha256 bytes url name] :as f}]
  (let [dest (local-path f)]
    (fs/create-dirs scratch)
    (when-not (ok-file? dest sha256 bytes)
      (when-not url (die name ": no upstream URL"))
      (let [tmp (str dest ".part")]
        (try (curl! tmp url)
             (when-not (ok-file? tmp sha256 bytes) (die name ": size or sha256 mismatch from " url " (the pin is never bypassed)"))
             (fs/move tmp dest {:replace-existing true})
             (finally (fs/delete-if-exists tmp)))))
    dest))

(defn content-type [name]
  (cond (str/ends-with? name ".zip") "application/zip" (str/ends-with? name ".tar.gz") "application/gzip" :else "application/octet-stream"))

(defn r2-has? [sha]
  (= "200" (str/trim (:out (shell {:out :string :continue true} "curl" "--silent" "--head" "--output" "/dev/null" "--write-out" "%{http_code}" "--header" "Cache-Control: no-cache" (str r2-base "/sha256/" sha))))))

(defn put-wrangler! [path {:keys [sha256 name]}]
  (shell {:out :string :err :string} "wrangler" "r2" "object" "put" (str bucket "/sha256/" sha256) "--file" (str path) "--content-type" (content-type name)
         "--cache-control" cache-control "--remote"))

(defn put-s3! [path {:keys [sha256 name]}]
  (let [ep (or (System/getenv "EMON_R2_ENDPOINT") (die "EMON_R2_ENDPOINT is not set"))
        ak (or (System/getenv "EMON_R2_ACCESS_KEY_ID") (die "EMON_R2_ACCESS_KEY_ID is not set"))
        sk (or (System/getenv "EMON_R2_SECRET_ACCESS_KEY") (die "EMON_R2_SECRET_ACCESS_KEY is not set"))]
    (shell "curl" "--fail" "--silent" "--show-error" "--aws-sigv4" "aws:amz:auto:s3" "--user" (str ak ":" sk)
           "--header" (str "Content-Type: " (content-type name)) "--header" (str "Cache-Control: " cache-control)
           "--header" (str "x-amz-content-sha256: " sha256) "--upload-file" (str path) (str ep "/" bucket "/sha256/" sha256))))

(defn opt-all [args k] (set (for [[a b] (partition 2 1 args) :when (= a k)] b)))

(defn upload [args]
  (let [backend (or (first (opt-all args "--backend")) "wrangler")
        only (opt-all args "--pack")
        files (concat (filter #(or (empty? only) (only (:pack %))) (catalogue-files))
                      (when (some #{"--third-party"} args) (third-party-files)))
        put! (case backend "wrangler" put-wrangler! "s3" put-s3! (die "unknown backend " backend))]
    (doseq [f files :let [sha (:sha256 f)]]
      (if (r2-has? sha)
        (println "  skip  " sha (:name f) "(key exists; immutable)")
        (let [path (fetch-verified! f)]
          ;; belt and braces: the bytes about to leave this machine are re-hashed.
          (when-not (ok-file? path sha (:bytes f)) (die (:name f) ": refusing to upload bytes that do not match the pin"))
          (put! path f)
          (println "  put   " sha (:name f) (:bytes f) "bytes"))))
    (println "  ok   upload:" (count files) "files")))

(defn verify-mirrors [args]
  (let [only (opt-all args "--pack")
        files (filter #(or (empty? only) (only (:pack %))) (catalogue-files))
        gh-base (second (:mirrors (edn/read-string (slurp "release/packs/hosting.edn"))))
        bad (atom [])]
    (fs/create-dirs scratch)
    (doseq [{:keys [sha256 bytes asset pack rev] fname :name} files
            [label url] [["r2" (str r2-base "/sha256/" sha256)]
                         ["github" (-> gh-base (str/replace "{id}" pack) (str/replace "{rev}" (str rev)) (str/replace "{file}" fname))]]]
      (let [tmp (str scratch "/verify.part")
            res (try (curl! tmp url) (if (ok-file? tmp sha256 bytes) :ok :mismatch) (catch Exception _ :missing))]
        (fs/delete-if-exists tmp)
        (println (format "  %-6s %-8s %s" (name res) label asset))
        (when-not (= res :ok) (swap! bad conj (str label " " asset " " (name res))))))
    (if (seq @bad)
      (die (count @bad) " mirror file(s) wrong: " (str/join "; " @bad))
      (println "  ok   verify-mirrors:" (count files) "files, both mirrors, sha256 and size"))))

(defn release [args]
  (let [files (catalogue-files)
        dir (str scratch "/release")
        notes (or (first (opt-all args "--notes")) (die "--notes FILE is required"))
        exists? (zero? (:exit (shell {:out :string :err :string :continue true} "gh" "release" "view" "packs" "-R" gh-repo)))
        have (if exists?
               (set (remove str/blank? (str/split-lines (:out (shell {:out :string} "gh" "release" "view" "packs" "-R" gh-repo "--json" "assets" "--jq" ".assets[].name")))))
               #{})]
    (fs/create-dirs dir)
    (when-not exists?
      (shell "gh" "release" "create" "packs" "-R" gh-repo "--prerelease" "--latest=false" "--title" "packs" "--notes-file" notes))
    (spit (str dir "/SHA256SUMS") (apply str (for [f (sort-by :asset files)] (str (:sha256 f) "  " (:asset f) "\n"))))
    (fs/copy "release/packs/packs.json" (str dir "/packs.json") {:replace-existing true})
    (doseq [nm ["SHA256SUMS" "packs.json"]]
      (shell "gh" "release" "upload" "packs" "-R" gh-repo "--clobber" (str dir "/" nm)))
    (doseq [f files :when (not (have (:asset f)))]
      (let [src (fetch-verified! f) link (str dir "/" (:asset f))]
        (when-not (ok-file? src (:sha256 f) (:bytes f)) (die (:name f) ": refusing to upload bytes that do not match the pin"))
        (fs/delete-if-exists link) (fs/copy src link)
        (shell "gh" "release" "upload" "packs" "-R" gh-repo link)
        (fs/delete link)
        (println "  asset " (:asset f))))
    (println "  ok   release: packs has" (count files) "assets plus SHA256SUMS and packs.json")))

(let [[cmd & args] *command-line-args*]
  (case cmd
    "verify-mirrors" (verify-mirrors args)
    "upload" (upload args)
    "release" (release args)
    (die "usage: bb packs verify-mirrors | upload [--backend wrangler|s3] [--third-party] | release --notes FILE")))
