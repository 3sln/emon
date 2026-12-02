#!/usr/bin/env bb
;; The REDUCED ONNX Runtime of the mobile PP-OCR adapter (D932): ONNX Runtime 1.22.0 built from its pinned source with only the operators of PP-OCR's three models.
;;
;;   bb ort-reduced --check                       the pin file is well formed and the committed operator set is the pinned one (offline; `bb native --check` runs it)
;;   bb ort-reduced --fetch                       download the source and its dependencies into .cache/ppocr/ort-reduced/dl, each verified by SHA-256 and size
;;   bb ort-reduced --triple T [--jobs N]         build T's runtime from them into .cache/ppocr/ort-reduced/T/lib (+ manifest.edn)
;;   bb ort-reduced --triple T --fetch            fetch, then build
;;   bb ort-reduced --triple T --keep-tree        build again in the existing tree of an earlier build (an incremental development build; a release build is always fresh)
;;   bb ort-reduced --triple T --collect          collect the library of an earlier build of T again (nothing is rebuilt)
;;
;; T is a mobile triple or aarch64-apple-darwin (the parity build: the same configuration as the phones, run against the 225-answer reference, D932).
;; Nothing here downloads an unpinned byte: tools/ppocr/ort-reduced.edn holds the sha256 of every source and the operator list. The build's own dependency file (cmake/deps.txt, which pins by SHA-1
;; and https URLs) is rewritten to the verified local files, so cmake fetches nothing. Android needs ANDROID_NDK_HOME (r28c, as `bb native`); iOS needs Xcode.
(ns ppocr.ort-reduced
  (:require [babashka.fs :as fs] [babashka.process :refer [shell]] [clojure.edn :as edn] [clojure.string :as str]
            [ppocr.ort :as ort]))

(def pins (edn/read-string (slurp "tools/ppocr/ort-reduced.edn")))
(def root ".cache/ppocr/ort-reduced")
(def dl-dir (str root "/dl"))

(defn- hex64? [s] (boolean (and (string? s) (re-matches #"[a-f0-9]{64}" s))))
(defn- pinned-files [] (cons (:source pins) (:deps pins)))

(defn check-pins!
  "The pin file is well formed, and the operator set it names is the committed one."
  []
  (let [bad (atom []) f! (fn [& m] (swap! bad conj (apply str m)))]
    (when-not (= "1.22.0" (:version pins)) (f! "version"))
    (doseq [{:keys [file url bytes sha256] :as p} (pinned-files)]
      (when-not (and (re-matches #"[A-Za-z0-9_.+-]+" (str file)) (str/starts-with? (str url) "https://") (pos-int? bytes) (hex64? sha256))
        (f! "pin " file ": file, url, bytes or sha256"))
      (when (str/includes? (str url) "github.com/microsoft/onnxruntime") (f! "pin " file ": the dead GitHub URL"))
      (when (and (not= p (:source pins)) (not (re-matches #"[a-f0-9]{40}" (str (:sha1 p))))) (f! "dependency " (:id p) ": no sha1 (the build's own check)")))
    (when-not (= (count (:deps pins)) (count (set (map :id (:deps pins))))) (f! "duplicate dependency id"))
    (let [{:keys [file sha256]} (:ops pins)]
      (when-not (and (fs/regular-file? file) (= sha256 (ort/sha-file file))) (f! "the operator set " file " is not the pinned one")))
    (let [{:keys [file sha256]} (:requirements pins)]
      (when-not (and (fs/regular-file? file) (= sha256 (ort/sha-file file))) (f! "the Python requirements " file " are not the pinned ones")))
    (when (seq @bad) (throw (ex-info (str "ort-reduced.edn: " (str/join "; " @bad)) {})))
    (println "ort-reduced: pins well formed;" (count (:deps pins)) "dependencies, the source" (:file (:source pins)) "and the operator set" (:file (:ops pins)))))

(def mirror-base (first (:mirrors (edn/read-string (slurp "release/packs/hosting.edn")))))

(defn fetch-one!
  "The pinned file in dl-dir. Tries the content-addressed mirror (<mirror>/sha256/<hex>, D934) first, then the original URL; either way the bytes must match the pin's size and sha256."
  [{:keys [file url bytes sha256]}]
  (let [dest (str dl-dir "/" file)
        valid? #(and (fs/regular-file? %) (= bytes (fs/size %)) (= sha256 (ort/sha-file %)))]
    (fs/create-dirs dl-dir)
    (when-not (valid? dest)
      (let [tmp (str (fs/create-temp-file {:dir dl-dir :prefix "download-"}))
            try-url (fn [u] (and (zero? (:exit (shell {:shutdown nil :continue true} "curl" "--fail" "--location" "--silent" "--show-error" "--retry" "3" "--connect-timeout" "30" "--max-time" "1800" "--output" tmp u)))
                                 (valid? tmp)))]
        (try
          (when-not (or (try-url (str mirror-base "/sha256/" sha256)) (try-url url))
            (throw (ex-info "size or sha256 mismatch (or unreachable) at the mirror and at the origin: the pin is never bypassed" {:file file :url url})))
          (fs/move tmp dest {:replace-existing true})
          (finally (fs/delete-if-exists tmp)))))
    dest))

(defn verified-file
  "A pinned file already in the download directory, checked again (the build never uses a file it did not verify)."
  [{:keys [file bytes sha256]}]
  (let [dest (str dl-dir "/" file)]
    (when-not (and (fs/regular-file? dest) (= bytes (fs/size dest)) (= sha256 (ort/sha-file dest)))
      (throw (ex-info (str file " is missing or changed in " dl-dir "; run bb ort-reduced --fetch") {})))
    (str (fs/absolutize dest))))

(defn fetch! [] (doseq [p (pinned-files)] (println "  fetch" (:file p)) (fetch-one! p)))

;; ------------------------------------------------------------------------------------------------ the build tree
(defn- build-dir [triple] (str root "/build/" triple))

(defn prepare-source!
  "Extract the verified source into build/<triple>/src and point its dependency list at the verified local files (SHA-1 as the file's own check)."
  [triple]
  (let [src (:source pins) tarball (verified-file src) dir (build-dir triple) tree (str dir "/src")
        by-id (into {} (map (juxt :id identity)) (:deps pins))
        deps (into {} (for [[id p] by-id] [id [(verified-file p) (:sha1 p)]]))]
    (fs/delete-tree dir)
    (fs/create-dirs (str dir "/x"))
    (shell {:shutdown nil} "tar" "-xzf" tarball "-C" (str dir "/x"))
    (let [inner (first (fs/list-dir (str dir "/x")))]
      (fs/move inner tree))
    (fs/delete-tree (str dir "/x"))
    (let [file (str tree "/cmake/deps.txt")
          lines (str/split-lines (slurp file))
          out (for [l lines]
                (if (or (str/blank? l) (str/starts-with? l "#")) l
                    (let [[id url sha1] (str/split l #";")]
                      (if-let [[path sha] (get deps id)] (str id ";" path ";" sha) l))))]
      (spit file (str (str/join "\n" out) "\n")))
    tree))

(defn- python-env!
  "A virtual environment with the one Python module ONNX Runtime's operator-reduction step needs (flatbuffers), installed only against the pinned hashes."
  []
  (let [venv (str (fs/absolutize (str root "/venv")))]
    (when-not (fs/exists? (str venv "/bin/python"))
      (shell {:shutdown nil} "python3" "-m" "venv" venv)
      (shell {:shutdown nil} (str venv "/bin/python") "-m" "pip" "install" "--quiet" "--no-deps" "--require-hashes" "--only-binary=:all:" "-r" (str (fs/absolutize (:file (:requirements pins))))))
    (str venv "/bin/python")))

(defn- ndk [] (or (System/getenv "ANDROID_NDK_HOME") (throw (ex-info "ANDROID_NDK_HOME is not set (NDK r28c)" {}))))

(defn- triple-args [triple]
  (let [p (or (get-in pins [:platforms triple]) (throw (ex-info (str "no reduced runtime for " triple) {})))]
    (case (:os p)
      :android ["--android" "--android_abi" (:abi p) "--android_api" "24" "--android_ndk_path" (ndk) "--android_sdk_path" (str (fs/parent (ndk)))
                "--build_shared_lib" "--cmake_generator" "Unix Makefiles"
                "--cmake_extra_defines" "CMAKE_SHARED_LINKER_FLAGS=-Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384"]
      ;; --no_kleidiai: the static framework's single pre-link (`ld -r`) takes the ONNX Runtime libraries and no KleidiAI one, so a KleidiAI build leaves the archive with undefined
      ;; kai_* symbols. Microsoft's own iOS archive has none either. (macOS and Android keep it: it is only used by int8 and SME paths, none of PP-OCR's float graphs.)
      :ios ["--no_kleidiai" "--use_xcode" "--ios" "--apple_sysroot" (:sdk p) "--osx_arch" "arm64" "--apple_deploy_target" (:deployment p) "--build_apple_framework"]
      :mac ["--build_shared_lib" "--cmake_extra_defines" "CMAKE_OSX_ARCHITECTURES=arm64" (str "CMAKE_OSX_DEPLOYMENT_TARGET=" (:deployment p))])))

(defn- ios-archive!
  "One static library of every archive the iOS build made (ONNX Runtime's own and its dependencies'), members kept apart. NOT the build's `static_framework` archive: that one is the
  single object of an `ld -r` pre-link, which the final link cannot take apart again, so every kernel compiled in stays in the app (11.7 MB against 6.6 MB for the same build, D932)."
  [cfg out]
  (let [libs (sort (for [f (fs/glob cfg "**/lib*.a") :let [p (str f)]
                         :when (not (re-find #"/(static_framework|static_libraries|onnxruntime\.framework)/|-src/" p))] p))]
    (when-not (some #(str/ends-with? % "/libonnxruntime_session.a") libs) (throw (ex-info "the iOS build made no libonnxruntime_session.a" {})))
    (apply shell {:shutdown nil :err :discard} "/usr/bin/libtool" "-static" "-o" out libs)
    out))

(defn- built-lib [triple dir]
  (let [p (get-in pins [:platforms triple]) cfg (str dir "/build/MinSizeRel")]
    (case (:os p)
      :android [(str cfg "/libonnxruntime.so") "lib/libonnxruntime.so"]
      :ios [(ios-archive! cfg (str dir "/libonnxruntime.a")) "lib/libonnxruntime.a"]
      :mac [(str cfg "/libonnxruntime.1.22.0.dylib") "lib/libonnxruntime.1.22.0.dylib"])))

(defn- strip-tool [triple]
  (case (get-in pins [:platforms triple :os])
    :android (str (ndk) "/toolchains/llvm/prebuilt/" (if (str/includes? (System/getProperty "os.name") "Mac") "darwin" "linux") "-x86_64/bin/llvm-strip")
    nil))

(defn build!
  "Build TRIPLE's runtime and collect it into .cache/ppocr/ort-reduced/T. With `collect-only?` the existing build tree is collected again (nothing is rebuilt)."
  [triple jobs & [collect-only? keep-tree?]]
  (check-pins!)
  (let [tree (if (or collect-only? keep-tree?) (str (build-dir triple) "/src") (prepare-source! triple)) dir (build-dir triple)
        py (python-env!)
        ops (str (fs/absolutize (:file (:ops pins))))
        out (str root "/" triple)
        ;; python -I (isolated: no user site, no cwd or script directory on the path) running the source's own build.py, whose directory is put on the path by hand
        run-py "import sys, runpy; p = sys.argv[1]; sys.path.insert(0, p.rsplit('/', 1)[0]); sys.argv = sys.argv[1:]; runpy.run_path(p, run_name='__main__')"
        args (concat ["-I" "-c" run-py (str tree "/tools/ci_build/build.py") "--build_dir" (str (fs/absolutize dir) "/build") "--config" "MinSizeRel" "--update" "--build"
                      "--skip_tests" "--parallel" (str jobs) "--disable_ml_ops" "--include_ops_by_config" ops
                      "--cmake_extra_defines" "onnxruntime_BUILD_UNIT_TESTS=OFF"]
                     (triple-args triple))]
    (when-not collect-only?
      (println "ort-reduced: building" triple "with" jobs "jobs; this takes a while")
      (apply shell {:shutdown nil :extra-env {"GIT_CONFIG_GLOBAL" "/dev/null"}} py args))
    (let [[from to] (built-lib triple (str (fs/absolutize dir)))]
      (when-not (fs/regular-file? from) (throw (ex-info (str "the build made no " from) {})))
      (fs/delete-tree out)
      (fs/create-dirs (str out "/lib"))
      (fs/copy from (str out "/" to))
      (when-let [strip (strip-tool triple)] (shell {:shutdown nil} strip "--strip-unneeded" (str out "/" to)))
      (when (= :mac (get-in pins [:platforms triple :os]))
        (fs/create-sym-link (str out "/lib/libonnxruntime.dylib") "libonnxruntime.1.22.0.dylib"))
      (fs/copy (str tree "/LICENSE") (str out "/LICENSE"))
      (fs/copy (str tree "/ThirdPartyNotices.txt") (str out "/ThirdPartyNotices.txt"))
      (let [lib (str out "/" to)]
        (spit (str out "/manifest.edn")
              (pr-str {:triple triple :version (:version pins) :source (select-keys (:source pins) [:file :sha256 :swhid]) :ops (select-keys (:ops pins) [:file :sha256])
                       :lib to :bytes (fs/size lib) :sha256 (ort/sha-file lib)})))
      (println "ort-reduced:" triple "->" out (fs/size (str out "/" to)) "bytes"))))

(defn -main [args]
  (let [flag? (set args)
        opt (fn [k] (second (drop-while #(not= k %) args)))]
    (check-pins!)
    (cond
      (flag? "--check") nil
      (flag? "--fetch") (do (fetch!) (when-let [t (opt "--triple")] (build! t (or (opt "--jobs") "4"))))
      (opt "--triple") (build! (opt "--triple") (or (opt "--jobs") "4") (flag? "--collect") (flag? "--keep-tree"))
      :else (do (println "usage: bb ort-reduced --check | --fetch | --triple T [--jobs N] [--fetch]") (System/exit 2)))))

(when (= *file* (System/getProperty "babashka.file"))
  (-main *command-line-args*))
