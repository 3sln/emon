#!/usr/bin/env bb
;; The pinned ONNX Runtime of tools/ppocr/runtimes.edn (ORTPIN, D906): fetch Microsoft's package, verify it whole and again entry by entry, install into
;; .cache/ppocr/<directory>/ in the layout of the old release archives (lib/, include/, LICENSE, ThirdPartyNotices.txt). Never a gate; never anything unpinned.
;;
;;   bb tools/ppocr/ort.clj [--fetch] [--triple T | --host | --desktop | --mobile | --all]   install (default: this host). Without --fetch a package that is not
;;                                                                                          in .cache/ppocr already is an error, nothing is downloaded.
;;   bb tools/ppocr/ort.clj --check                                                          the pin file alone is well formed (offline; run by `bb native --check`)
(ns ppocr.ort
  (:require [babashka.fs :as fs] [babashka.process :refer [shell]] [clojure.edn :as edn]
            [clojure.java.io :as io] [clojure.string :as str]))
(import '[java.security MessageDigest] '[java.util.zip ZipFile])

(def pins (edn/read-string (slurp "tools/ppocr/runtimes.edn")))
(def root ".cache/ppocr")

(defn hex [bs] (apply str (map #(format "%02x" (bit-and % 255)) bs)))
(defn sha-bytes [bs] (hex (.digest (MessageDigest/getInstance "SHA-256") ^bytes bs)))
(defn sha-file [p]
  (with-open [in (java.io.FileInputStream. (str p))]
    (let [md (MessageDigest/getInstance "SHA-256") buf (byte-array 1048576)]
      (loop [] (let [n (.read in buf)] (when (pos? n) (.update md buf 0 n) (recur))))
      (hex (.digest md)))))

(defn host-triple []
  (let [os (System/getProperty "os.name") arm (#{"aarch64" "arm64"} (System/getProperty "os.arch"))]
    (cond (str/includes? os "Mac") (if arm "aarch64-apple-darwin" "x86_64-apple-darwin")
          (str/includes? os "Linux") (if arm "aarch64-unknown-linux-gnu" "x86_64-unknown-linux-gnu")
          (str/includes? os "Windows") "x86_64-pc-windows-msvc")))

(defn platform [triple] (or (get-in pins [:platforms triple]) (get-in pins [:mobile-platforms triple])))

(defn- entry-pin? [{:keys [entry bytes sha256]}]
  (and (string? entry) (not (str/blank? entry)) (pos-int? bytes)
       (string? sha256) (re-matches #"[a-f0-9]{64}" sha256)))

(defn check-pins!
  "Check pin fields, HTTPS URLs, source and nested archive references, and unique platform directories."
  []
  (let [bad (atom [])
        f! (fn [& m] (swap! bad conj (apply str m)))
        hex64? #(boolean (and (string? %) (re-matches #"[a-f0-9]{64}" %)))
        file-pin? (fn [p] (and (entry-pin? p) (string? (:to p)) (not (str/includes? (:to p) ".."))))]
    (when-not (= "1.22.0" (:version pins)) (f! "version"))
    (doseq [[id s] (:sources pins)]
      (when-not (and (re-matches #"[A-Za-z0-9_.-]+" (:file s)) (str/starts-with? (:url s) "https://") (pos-int? (:bytes s)) (hex64? (:sha256 s)))
        (f! "source " id ": file, url, bytes or sha256"))
      (when (str/includes? (:url s) "github.com/microsoft/onnxruntime") (f! "source " id ": the dead GitHub URL"))
      (doseq [[archive a] (:archives s)]
        (when-not (entry-pin? a) (f! "source " id ": bad archive pin " archive)))
      (doseq [p (concat (:include s) (:notices s) (mapcat :include (vals (:archives s))))]
        (when-not (file-pin? p) (f! "source " id ": bad entry pin " (:entry p)))))
    (doseq [[t p] (concat (:platforms pins) (:mobile-platforms pins))]
      (when-not (get-in pins [:sources (:source p)]) (f! t ": no source " (:source p)))
      (when (and (:archive p) (not (get-in pins [:sources (:source p) :archives (:archive p)])))
        (f! t ": no nested archive " (:archive p)))
      (when-not (re-matches #"onnxruntime-[a-z0-9_-]+-1\.22\.0" (str (:directory p))) (f! t ": directory"))
      (when-not (seq (:libs p)) (f! t ": no libraries"))
      (doseq [l (:libs p)] (when-not (file-pin? l) (f! t ": bad library pin " (:entry l)))))
    (let [dirs (map :directory (vals (merge (:platforms pins) (:mobile-platforms pins))))]
      (when-not (= (count dirs) (count (set dirs))) (f! "two platforms share a directory")))
    (when (seq @bad) (throw (ex-info (str "runtimes.edn: " (str/join "; " @bad)) {})))
    (println "ort: pins well formed;" (count (:platforms pins)) "desktop and" (count (:mobile-platforms pins)) "mobile platforms, from"
             (str/join ", " (for [[id s] (:sources pins)] (str id " " (:file s)))))))

(defn fetch-source!
  "The package file of source ID in .cache/ppocr, verified whole (size and SHA-256); downloaded only when `fetch?`."
  [id fetch?]
  (let [{:keys [file url bytes sha256]} (get-in pins [:sources id])
        dest (str root "/" file)
        valid? #(and (fs/regular-file? %) (= bytes (fs/size %)) (= sha256 (sha-file %)))]
    (when (fs/sym-link? dest) (throw (ex-info "package must not be a symlink" {:file file})))
    (when-not (valid? dest)
      (when-not fetch? (throw (ex-info (str file " is missing or changed in " root "; run bb ppocr-fetch (or bb tools/ppocr/ort.clj --fetch)") {})))
      (let [tmp (str (fs/create-temp-file {:dir root :prefix "download-"}))]
        (try
          (shell {:shutdown nil} "curl" "--fail" "--location" "--silent" "--show-error" "--retry" "3" "--connect-timeout" "30" "--max-time" "900" "--output" tmp url)
          (when-not (valid? tmp) (throw (ex-info "package size or sha256 mismatch: the pin is never bypassed" {:file file :url url})))
          (fs/move tmp dest {:replace-existing true})
          (finally (fs/delete-if-exists tmp)))))
    dest))

(defn- entry-stream [^ZipFile zip entry]
  (let [e (or (.getEntry zip entry) (throw (ex-info (str "package has no entry " entry) {})))]
    (.getInputStream zip e)))

(defn- install-entries! [zip entries dir triple]
  (doseq [{:keys [entry to bytes sha256 links]} entries]
    (let [b (with-open [in (entry-stream zip entry)] (.readAllBytes in))
          dest (str dir "/" to)]
      (when-not (and (= bytes (count b)) (= sha256 (sha-bytes b)))
        (throw (ex-info "entry size or sha256 mismatch" {:entry entry :triple triple})))
      (fs/create-dirs (fs/parent dest))
      (with-open [o (io/output-stream dest)] (.write o ^bytes b))
      (doseq [l links]
        (fs/create-sym-link (str dir "/" l) (fs/file-name to))))))

(defn- install-nested! [zip {:keys [entry bytes sha256 include]} libs dir triple]
  (let [tmp (fs/create-temp-file {:dir root :prefix "nested-"})]
    (try
      (with-open [in (entry-stream zip entry)
                  out (io/output-stream (str tmp))]
        (io/copy in out))
      (when-not (and (= bytes (fs/size tmp)) (= sha256 (sha-file tmp)))
        (throw (ex-info "nested archive size or sha256 mismatch" {:entry entry :triple triple})))
      (with-open [inner (ZipFile. (str tmp))]
        (install-entries! inner (concat include libs) dir triple))
      (finally (fs/delete-if-exists tmp)))))

(defn mobile? [triple] (contains? (:mobile-platforms pins) triple))

(defn reduced-dir
  "Where `bb ort-reduced --triple T` leaves the reduced runtime (D932). The mobile triples ship THAT runtime; the full one's pins stay for the headers, the notices and the baseline."
  [triple] (str root "/ort-reduced/" triple))

(defn reduced-manifest
  "The built reduced runtime of mobile TRIPLE: {:lib relative-path :bytes :sha256 :file absolute-path}, checked against its own manifest; an error says how to build it."
  [triple]
  (let [dir (reduced-dir triple) mf (str dir "/manifest.edn")]
    (when-not (fs/regular-file? mf)
      (throw (ex-info (str "no reduced ONNX Runtime for " triple " in " dir "; run bb ort-reduced --fetch --triple " triple) {})))
    (let [m (edn/read-string (slurp mf)) f (str dir "/" (:lib m))]
      (when-not (and (= (:version m) (:version pins)) (fs/regular-file? f) (= (:bytes m) (fs/size f)) (= (:sha256 m) (sha-file f)))
        (throw (ex-info (str dir " changed since it was built; run bb ort-reduced --triple " triple) {})))
      (assoc m :file f))))

(defn install!
  "Extract and verify TRIPLE's runtime from the pinned package. A packager owns its staging directory. A mobile triple gets the headers and notices of the package and the
  library of the REDUCED build (D932) instead of the package's full one."
  ([triple fetch?] (install! triple fetch? root))
  ([triple fetch? out]
   (let [p (or (platform triple) (throw (ex-info (str "no ONNX Runtime pin for " triple) {})))
         src (get-in pins [:sources (:source p)])
         nested (when-let [archive (:archive p)]
                  (or (get-in src [:archives archive])
                      (throw (ex-info "missing nested archive pin" {:archive archive :triple triple}))))
         _ (when (fs/sym-link? root) (throw (ex-info "ppocr cache must not be a symlink" {})))
         _ (fs/create-dirs root)
         pkg (fetch-source! (:source p) fetch?)
         dir (str out "/" (:directory p))
         libs (if (mobile? triple) [] (:libs p))]
     (when (mobile? triple) (reduced-manifest triple))
     (fs/delete-tree dir)
     (with-open [zf (ZipFile. ^String pkg)]
       (if nested
         (install-nested! zf nested libs dir triple)
         (install-entries! zf (concat (:include src) libs) dir triple))
       (install-entries! zf (:notices src) dir triple))
     (when (mobile? triple)
       (let [{:keys [lib file]} (reduced-manifest triple)]
         (fs/create-dirs (fs/parent (str dir "/" lib)))
         (fs/copy file (str dir "/" lib) {:replace-existing true})))
     (println "ort:" triple "->" dir "(" (:file src) ")")
     dir)))

(defn -main [args]
  (let [flag? (set args)
        triple (second (drop-while #(not= "--triple" %) args))
        fetch? (flag? "--fetch")
        triples (cond (flag? "--check") []
                      triple [triple]
                      (flag? "--all") (concat (keys (:platforms pins)) (keys (:mobile-platforms pins)))
                      (flag? "--desktop") (keys (:platforms pins))
                      (flag? "--mobile") (keys (:mobile-platforms pins))
                      :else [(host-triple)])]
    (check-pins!)
    (when-not (flag? "--check")
      (doseq [t triples] (install! t fetch?)))))

(when (= *file* (System/getProperty "babashka.file"))
  (-main *command-line-args*))
