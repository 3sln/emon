#!/usr/bin/env bb
;; The pack mirrors (P13.17, D934): populate and check the two places a default download reads, from release/packs/hosting.edn.
;;   R2 `https://emon-packs.3sln.com/sha256/<hex>`   the primary, content addressed: the key is the SHA-256 of the bytes; immutable, never overwritten
;;   GitHub release `packs` of 3sln/emon              the fallback and the place to download by hand: assets `{id}@{rev}-{file}`, SHA256SUMS, packs.json
;; Every byte uploaded was first checked against the catalogue's (or the reduced-ORT pin file's) sha256 and size. A pin is never bypassed.
;;
;;   bb packs verify-mirrors [--pack ID]...        download every catalogue file from BOTH mirrors, check sha256 and size (network). Exit 1 on any miss.
;;   bb packs upload [--backend wrangler|s3] [--third-party] [--pack ID]...
;;                                                  fetch each file from its pinned upstream into $EMON_SCRATCH/packsmirror, verify, and put it at R2 sha256/<hex> unless
;;                                                  that key exists. `wrangler` (default) uses the logged-in wrangler; `s3` signs the requests itself (SigV4) with the CI's existing
;;                                                  EMON_S3_ENDPOINT / _REGION / _ACCESS_KEY_ID / _SECRET_ACCESS_KEY / _PATH_STYLE; the bucket is `emon-packs`, or $EMON_PACKS_BUCKET
;;                                                  (never EMON_CORPUS_BUCKET, which is the corpus bucket; D936). --dry-run lists what would be put and puts nothing. --third-party adds
;;                                                  the reduced-ORT archives of tools/ppocr/ort-reduced.edn (D932).
;;   bb packs mirror-test                           the s3 path against a fake S3 endpoint: SigV4 checked, a present key skipped, headers, refusal of bad bytes.
;;   bb packs release [--notes FILE]                create (or complete) the `packs` GitHub release and upload every asset not already there (gh).
;; NOT a gate: it needs the network and credentials.
(require '[babashka.fs :as fs]
         '[babashka.process :refer [shell process]]
         '[clojure.edn :as edn]
         '[clojure.string :as str])
(require '[babashka.classpath :as cp])
(cp/add-classpath (str (fs/parent (fs/absolutize (or (System/getProperty "babashka.file") "tools/packs_mirror.clj")))))
(require '[corpus :as corpus])
(import '[java.security MessageDigest])

(def bucket (or (not-empty (System/getenv "EMON_PACKS_BUCKET")) "emon-packs"))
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

(defn s3-config
  "The S3 settings from an environment map (never a .env file): EMON_S3_ENDPOINT/REGION/ACCESS_KEY_ID/SECRET_ACCESS_KEY/PATH_STYLE; the bucket is EMON_PACKS_BUCKET or `emon-packs`.
  Returns {:cfg ..} or {:missing [names]}. Values are never printed."
  [env]
  (let [missing (vec (remove #(not-empty (get env %)) ["EMON_S3_ENDPOINT" "EMON_S3_REGION" "EMON_S3_ACCESS_KEY_ID" "EMON_S3_SECRET_ACCESS_KEY"]))
        ep (str/replace (str (get env "EMON_S3_ENDPOINT")) #"/+$" "")]
    (cond (seq missing) {:missing missing}
          (not (re-matches #"https?://[^/]+" ep)) {:missing ["EMON_S3_ENDPOINT (must look like https://host[:port])"]}
          :else {:cfg {:endpoint ep :region (get env "EMON_S3_REGION") :prefix "" :access-key (get env "EMON_S3_ACCESS_KEY_ID")
                       :secret-key (get env "EMON_S3_SECRET_ACCESS_KEY")
                       :bucket (or (not-empty (get env "EMON_PACKS_BUCKET")) "emon-packs")
                       :path-style? (not (contains? #{"false" "0" "no" "off"} (str/lower-case (str (get env "EMON_S3_PATH_STYLE" "true")))))}})))

(defn s3-cfg! []
  (let [{:keys [cfg missing]} (s3-config (System/getenv))]
    (or cfg (die "s3 backend: not set: " (str/join ", " missing)))))

(defn key-of [sha] (str "sha256/" sha))

(defn s3-has?
  "HEAD the key through the S3 API (signed): true on 200, false on 404, otherwise stop."
  [cfg sha]
  (let [r (corpus/s3-request cfg :head (key-of sha) {})]
    (case (:status r) 200 true 404 false (die "HEAD " (key-of sha) ": HTTP " (:status r)))))

(defn put-s3!
  "PUT the verified bytes at sha256/<hex> with the immutable Cache-Control; `If-None-Match: *` so an existing object is never overwritten."
  [cfg path {:keys [sha256 name]}]
  (let [r (corpus/s3-request cfg :put (key-of sha256)
                             {:body (java.nio.file.Files/readAllBytes (fs/path path))
                              :headers {"content-type" (content-type name) "cache-control" cache-control "if-none-match" "*"}})]
    (when-not (<= 200 (:status r) 299) (die "PUT " (key-of sha256) ": HTTP " (:status r)))))

(defn opt-all [args k] (set (for [[a b] (partition 2 1 args) :when (= a k)] b)))

(defn upload-files
  "Put each of `files` not yet in the bucket. `has?` and `put!` are the backend; `fetch` makes the verified local bytes. dry-run lists and puts nothing.
  Returns {:put [...] :skipped [...]}."
  [files {:keys [has? put! fetch dry-run]}]
  (reduce (fn [acc f]
            (let [sha (:sha256 f)]
              (cond (has? sha) (do (println "  skip  " sha (:name f) "(key exists; immutable)") (update acc :skipped conj sha))
                    dry-run (do (println "  would put" sha (:name f) (:bytes f) "bytes") (update acc :put conj sha))
                    :else (let [path (fetch f)]
                            ;; belt and braces: the bytes about to leave this machine are re-hashed.
                            (when-not (ok-file? path sha (:bytes f)) (die (:name f) ": refusing to upload bytes that do not match the pin"))
                            (put! path f)
                            (println "  put   " sha (:name f) (:bytes f) "bytes")
                            (update acc :put conj sha)))))
          {:put [] :skipped []} files))

(defn upload [args]
  (let [backend (or (first (opt-all args "--backend")) "wrangler")
        only (opt-all args "--pack")
        dry-run (boolean (some #{"--dry-run"} args))
        files (concat (filter #(or (empty? only) (only (:pack %))) (catalogue-files))
                      (when (some #{"--third-party"} args) (third-party-files)))
        cfg (when (= backend "s3") (s3-cfg!))
        _ (when-not (#{"wrangler" "s3"} backend) (die "unknown backend " backend))
        res (upload-files files {:dry-run dry-run :fetch fetch-verified!
                                 :has? (if cfg #(s3-has? cfg %) r2-has?)
                                 :put! (if cfg #(put-s3! cfg %1 %2) put-wrangler!)})]
    (println (str "  ok   upload" (when dry-run " (dry run)") ": " (count files) " files, " (count (:put res)) (if dry-run " would be put, " " put, ") (count (:skipped res)) " already there"))))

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

(when (= (System/getProperty "babashka.file") *file*)
  (let [[cmd & args] *command-line-args*]
    (case cmd
      "verify-mirrors" (verify-mirrors args)
      "upload" (upload args)
      "release" (release args)
      (die "usage: bb packs verify-mirrors | upload [--backend wrangler|s3] [--dry-run] [--third-party] | release --notes FILE | mirror-test"))))
