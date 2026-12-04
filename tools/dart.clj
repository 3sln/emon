#!/usr/bin/env bb
;; The Dart and Flutter packages of emon (K7, P13.20, D895; D884, D885, D886, D896).   bb dart
;;
;;   host/dart/emon_core              the core: ffigen bindings over emon.h, the API, the hook that fetches libemon and pdfium
;;   host/dart/emon_ocr_*             one package for each OCR adapter (tesseract, ppocr, vision, winocr; mlkit is a Flutter plugin)
;;   host/dart/emon                   the pure-Dart turnkey (core + the platform's default adapter, packs fetched on demand)
;;   host/dart/emon_flutter           the Flutter turnkey (emon + ML Kit on Android + a ChangeNotifier for pack downloads)
;;   host/dart/emon_marks*            optional annotation SDK and financial label recognizer
;;   host/dart/examples/...           a CLI example and the Flutter example app
;;
;;   bb dart --bindings [--check]     regenerate lib/src/bindings.g.dart from host/c/include/{emon,emon_adapter}.h with ffigen (--check: fail when it differs)
;;   bb dart --packs [--check]        regenerate lib/src/packs.g.dart from release/packs/packs.json (--check: fail when it differs)
;;   bb dart --sha-table FILE         write lib/src/native_assets.g.dart from the SHA256SUMS of a release (the archives `emon-c-<version>-<triple>.tar.gz`), at release time (D886)
;;   bb dart --stamp DIR [--publishable] [--sums SHA256SUMS]  copy host/dart to DIR with `0.0.0-dev` replaced by version.edn's version (--publishable: hosted dependencies, no publish_to: none: what pub.dev gets;
;;                                    --sums: also write the SHA-256 table of that release's SHA256SUMS into the COPY, as --sha-table does into the checkout: what `release-ops dart` attaches, D900)
;;                                    --financial-pack DIR: include the two annotation packages and bundle the supplied model in the financial add-on
;;   bb dart --web-stage DIR [--wasm FILE] [--vendor DIR]  stage the files the web backend runs on and the browser test reads (DEVLOG D9xx): the JS SDK (host/js/src) as DIR/emon/sdk, emon.wasm (default: the
;;                                    staged npm package's, dist/stage/js, else kin/scripts/emon-wasm-build's) as DIR/emon/emon.wasm, the samples and fixtures the test converts, and, with --vendor
;;                                    (a directory with `tesseract/` and `pdfium/`, as `bb demo` builds them), the engines as DIR/emon/vendor
;;   bb dart --web-test [--wasm FILE] [--vendor DIR | --no-vendor] [--platform P]  stage into host/dart/emon_core/test/web_stage and run `dart test -p chrome test/web` there (P: chrome, default); needs Chrome (CHROME_EXECUTABLE).
;;                                    THE GATE `bb dart-web`: the vendor set (tesseract.js, its model and pdfium's wasm build) is the pinned one, prepared by default (pdfium.edn's SHA-256, package-lock.json's integrity
;;                                    hashes; the same files the demo and Pages ship) and a missing engine FAILS the tests; --no-vendor is the local opt-out that skips the OCR and render cases (refused when CI is set)
;;   bb dart --analyze                `dart analyze` for every package
;;   bb dart --test                   `dart test` for every pure-Dart package (needs `EMON_NATIVE_DIR`: a directory with the C archive(s) of `bb package --host c`)
;;   bb dart --check                  the drift checks and --analyze
;;
;; NOT a gate by itself (the tests need a built C library: `bb package --host c`); `bb package --host dart --check` is the consumer check.
(require '[babashka.fs :as fs]
         '[babashka.process :as p]
         '[cheshire.core :as json]
         '[clojure.edn :as edn]
         '[clojure.string :as str])

(def args (vec *command-line-args*))
(defn flag? [f] (some #{f} args))
(defn opt [f] (second (drop-while #(not= f %) args)))
(defn die [& xs] (binding [*out* *err*] (println (str "FAIL " (apply str xs)))) (System/exit 1))
(defn say [& xs] (println (apply str xs)) (flush))

(def root (str (fs/canonicalize ".")))
(def dart-root (str root "/host/dart"))
(def version (:version (edn/read-string (slurp "version.edn"))))

(defn sh [{:keys [dir env]} & cmd]
  (let [r (apply p/shell (cond-> {:out :string :err :string :continue true} dir (assoc :dir (str dir)) env (assoc :extra-env env)) (map str cmd))]
    {:exit (:exit r) :out (str (:out r)) :err (str (:err r))}))

(defn sh! [opts & cmd]
  (let [r (apply sh opts cmd)]
    (when-not (zero? (:exit r)) (die (str/join " " (take 4 cmd)) " failed (exit " (:exit r) ")\n" (:out r) (:err r)))
    r))

(def packages
  "Every package directory, the pure-Dart ones first (`test?`: `dart test` runs there)."
  [{:dir "emon_core" :test? true :web ["lib/src/emon_web.dart" "lib/src/pack_store_web.dart"]}
   {:dir "emon_ocr_tesseract" :test? true}
   {:dir "emon_ocr_ppocr" :test? true}
   {:dir "emon_ocr_vision" :test? true}
   {:dir "emon_ocr_winocr" :test? true}
   {:dir "emon" :test? true :web ["lib/src/turnkey_web.dart"]}
   {:dir "emon_marks" :test? true}
   {:dir "emon_marks_financial" :test? true}
   {:dir "emon_ocr_mlkit" :flutter? true}
   {:dir "emon_flutter" :flutter? true :test? true}])

;; ------------------------------------------------------------------------------------------------ the generated files

(defn dart-str [s] (str "'" (-> s (str/replace "\\" "\\\\") (str/replace "'" "\\'") (str/replace "$" "\\$")) "'"))
(defn dart-list [xs] (str "[" (str/join ", " (map dart-str xs)) "]"))

(defn packs-dart []
  (let [cat (json/parse-string (slurp "release/packs/packs.json") true)]
    (str "// GENERATED by `bb dart --packs` from release/packs/packs.json (release/packs/packs.edn, DEVLOG D885, D898). Do not edit.\n"
         "import 'packs.dart';\n\n"
         "/// The pack catalogue: what the C library verifies every pack against.\n"
         "const List<PackInfo> kPackCatalogue = [\n"
         (str/join ""
                   (for [pk (:packs cat)]
                     (str "  PackInfo(\n"
                          "    id: " (dart-str (:id pk)) ",\n"
                          "    rev: " (:rev pk) ",\n"
                          "    engine: " (dart-str (:engine pk)) ",\n"
                          "    kind: " (dart-str (:kind pk)) ",\n"
                          "    languages: " (dart-list (:langs pk)) ",\n"
                          "    scripts: " (dart-list (:scripts pk)) ",\n"
                          "    licence: " (dart-str (:licence pk)) ",\n"
                          "    files: [" (str/join ", " (for [f (:files pk)] (str "PackFile(" (dart-str (:name f)) ", " (dart-str (:sha256 f)) ", " (:bytes f) ")"))) "],\n"
                          "  ),\n")))
         "];\n")))

(defn write-or-check! [path content check?]
  (if check?
    (if (= content (when (fs/exists? path) (slurp path)))
      (say "ok   " path " is what it is generated from")
      (die path " is not what `bb dart " (if (str/includes? path "packs.g") "--packs" "--bindings") "` generates: run it and commit the result"))
    (do (spit path content) (say "wrote " path))))

(defn bindings! [check?]
  (let [pkg (str dart-root "/emon_core")
        out (if check? (str pkg "/.dart_tool/bindings.check.dart") (str pkg "/lib/src/bindings.g.dart"))]
    (sh! {:dir pkg} "dart" "pub" "get")
    (sh! {:dir pkg} "dart" "run" "tool/ffigen.dart" out)
    (when check?
      (let [committed (str pkg "/lib/src/bindings.g.dart")]
        (if (= (slurp out) (slurp committed))
          (say "ok   " committed " is what ffigen generates from host/c/include")
          (die committed " is not what ffigen generates from host/c/include: run `bb dart --bindings` and commit the result"))))
    (when-not check? (say "wrote " out))))

;; The SHA-256 table the build hook verifies the downloaded archives against, from the release's SHA256SUMS. Written at release time (D886), never committed with real values.
(defn native-table-dart [sums-file]
  (let [rows (for [l (str/split-lines (slurp sums-file))
                   :let [[_ sha f] (re-matches #"([0-9a-f]{64})\s+\*?(?:.*/)?(emon-c-(\d[^/]*?)-([a-z0-9_]+(?:-[a-z0-9_]+)+)\.tar\.gz)" l)]
                   :when sha]
               (let [[_ _ file ver triple] (re-matches #"([0-9a-f]{64})\s+\*?(?:.*/)?(emon-c-(\d[^/]*?)-([a-z0-9_]+(?:-[a-z0-9_]+)+)\.tar\.gz)" l)]
                 {:triple triple :file file :sha sha :ver ver}))]
    (when (empty? rows) (die sums-file " lists no emon-c-<version>-<triple>.tar.gz archive"))
    (str "// GENERATED at release time by `bb dart --sha-table` from the release's SHA256SUMS (DEVLOG D886). Do not edit.\n"
         "import 'native_assets.dart';\n\n"
         "const NativeAssetTable kNativeAssets = NativeAssetTable(\n"
         "  version: " (dart-str (:ver (first rows))) ",\n"
         "  archives: {\n"
         (str/join "" (for [r (sort-by :triple rows)] (str "    " (dart-str (:triple r)) ": NativeArchive(" (dart-str (:file r)) ", " (dart-str (:sha r)) "),\n")))
         "  },\n);\n")))

;; ------------------------------------------------------------------------------------------------ analyze, test, stamp

(defn pkg-dir [p] (str dart-root "/" (:dir p)))
(defn existing [ps] (filter #(fs/exists? (str (pkg-dir %) "/pubspec.yaml")) ps))
(defn pub-tool [p] (if (:flutter? p) ["flutter"] ["dart"]))

(defn analyze! []
  (doseq [p (existing packages)]
    (let [d (pkg-dir p)
          _ (apply sh! {:dir d} (concat (pub-tool p) ["pub" "get"]))
          r (apply sh {:dir d} (concat (pub-tool p) ["analyze" "--fatal-infos"]))]
      (if (zero? (:exit r))
        (say "ok   dart analyze " (:dir p))
        (die "dart analyze " (:dir p) "\n" (:out r) (:err r)))
      ;; the analyzer sees the VM's side of every conditional import: the web files are analysed by name (the browser test compiles them, D9xx)
      (when (:web p)
        (let [w (apply sh {:dir d} (concat ["dart" "analyze" "--fatal-infos"] (:web p)))]
          (if (zero? (:exit w))
            (say "ok   dart analyze " (:dir p) " (web files)")
            (die "dart analyze " (:dir p) " web files\n" (:out w) (:err w))))))))

(defn test! []
  (doseq [p (existing packages) :when (:test? p)]
    (let [d (pkg-dir p)]
      (when (fs/directory? (str d "/test"))
        (let [r (apply sh {:dir d :env (cond-> {} (System/getenv "EMON_NATIVE_DIR") (assoc "EMON_NATIVE_DIR" (System/getenv "EMON_NATIVE_DIR")))}
                       (concat (pub-tool p) ["test"]))]
          (if (zero? (:exit r)) (say "ok   dart test " (:dir p)) (die "dart test " (:dir p) "\n" (:out r) (:err r))))))))

(def ^:private mark-packages #{"emon_marks" "emon_marks_financial"})

(defn- dart-byte-string [bytes]
  (->> (.encodeToString (java.util.Base64/getEncoder) bytes)
       (partition-all 100)
       (map #(dart-str (apply str %)))
       (str/join "\n      ")))

(defn- bundled-financial-model [pack]
  (let [manifest (fs/read-all-bytes (fs/path pack "manifest.json"))
        weights (fs/read-all-bytes (fs/path pack "weights.i8"))]
    (when (> (+ (alength manifest) (alength weights)) 100000)
      (die "financial embedding exceeds 100 KB"))
    (str "// Generated from the shared financial embedding during staging.\n"
         "({String manifest, String weights})? get bundledFinancialModel => (\n"
         "  manifest: " (dart-byte-string manifest) ",\n"
         "  weights: " (dart-byte-string weights) ",\n);\n")))

(defn stamp! [dir publishable? sums financial-pack]
  (let [bundled (when financial-pack (bundled-financial-model financial-pack))]
    (fs/delete-tree dir)
    (let [skip? (fn [f] (let [parts (map str (fs/components (fs/relativize dart-root f)))]
                           (or (some #{".dart_tool" "build" "Pods" ".gradle" ".idea" "web_stage"} parts)
                               (and (nil? bundled) (contains? mark-packages (first parts)))
                               (and publishable? (= ["emon_marks_financial" "test"] (vec (take 2 parts)))))))]
      (doseq [f (file-seq (java.io.File. dart-root))
              :when (and (.isFile f) (not (skip? (.toPath f))) (not (#{"pubspec.lock" "local.properties"} (.getName f)))
                   ;; the development overrides (sibling paths) are not part of what is published (pub ignores the file too); the side-by-side consumer tree keeps them
                   (not (and publishable? (= "pubspec_overrides.yaml" (.getName f)))))]
        (let [dst (fs/path dir (fs/relativize dart-root (.toPath f)))]
          (fs/create-dirs (fs/parent dst))
          (fs/copy f dst {:copy-attributes true}))))
    (doseq [f (file-seq (java.io.File. dir))
            :when (and (.isFile f) (re-find #"\.(yaml|dart|kt|gradle|md|podspec|swift)$" (.getName f)))]
      (let [s (slurp f)
            pubspec? (and (= "pubspec.yaml" (.getName f)) (not (str/includes? (str f) "/examples/")))
            s (str/replace s "0.0.0-dev" version)
            ;; the development `hooks: user_defines` of a package's own pubspec (a path into this checkout's dist/c) is not part of what is published
            s (if pubspec?
                (let [i (str/index-of s "# Development in this repository")] (if i (str (str/trimr (subs s 0 i)) "\n") s))
                s)
            ;; PUBLISHABLE: the sibling dependencies are hosted (`emon_core: ^0.0.0-dev`, stamped above to ^version); a checkout resolves them through pubspec_overrides.yaml, which --publishable leaves out.
            ;; The source pubspecs carry no `publish_to: none` (D960); the replace only keeps older trees publishable.
            s (if (and publishable? pubspec?)
                (str/replace s #"publish_to: none\n" "")
                s)]
        (spit f s)))
    ;; K5 (D886, D905): the release's SHA-256 table goes into the STAMPED COPY, never the checkout, so a release run leaves nothing to clean up
    (when sums
      (spit (str dir "/emon_core/lib/src/native_assets.g.dart") (native-table-dart sums))
      (say "wrote the SHA-256 table of " sums " into " dir "/emon_core/lib/src/native_assets.g.dart"))
    (when bundled
      (spit (str dir "/emon_marks_financial/lib/src/bundled_model.dart") bundled))
    (say "stamped " version " into " dir (when publishable? " (publishable)"))))

;; ------------------------------------------------------------------------------------------------ the web backend

(def web-samples
  "What the browser test converts: a born-digital PDF, an image, a scan, and an encrypted PDF for the error test."
  ["samples/invoice.pdf" "samples/image-statement.png" "samples/scan-plain.pdf" "test/pdf/p3/crypt-aes-128-user.pdf"])

(defn find-wasm []
  (or (opt "--wasm")
      (System/getenv "EMON_WASM")
      ;; build it from THIS tree (the pinned nightly, incremental): never a staged module of an older tree, which lacks the current exports
      (let [r (sh {} "kin/scripts/emon-wasm-build")]
        (when (zero? (:exit r)) (str/trim (:out r))))
      (first (filter fs/exists? ["dist/stage/js/emon.wasm"]))
      (die "no emon.wasm and it did not build: `bb package --host js`, kin/scripts/emon-wasm-build, or pass --wasm FILE")))

;; THE VENDOR SET the OCR and render cases need (D9xx). The same pinned sources the demo and the Pages build use (tools/demo/build.clj): pdfium's WebAssembly build from
;; tools/pdfium/pdfium.edn (`bb pdfium-fetch --platform wasm` checks the archive's SHA-256 before unpacking it), and tesseract.js, its LSTM cores and the English model from
;; host/js/package-lock.json (`npm ci --prefix host/js` checks every package's integrity hash). Nothing else is downloaded.
(def vendor-default ".cache/dart-web/vendor")

(defn vendor-prepare! []
  (let [pin (edn/read-string (slurp "tools/pdfium/pdfium.edn"))
        pd (str ".cache/pdfium/" (str/replace (:version pin) "/" "-") "/wasm")
        nm "host/js/node_modules"
        tess-ok? #(fs/exists? (str nm "/tesseract.js/dist/worker.min.js"))]
    (when-not (fs/exists? (str pd "/lib/pdfium.mjs"))
      (say "fetching the pinned pdfium wasm build (bb pdfium-fetch --platform wasm)")
      (sh! {} "bb" "pdfium-fetch" "--platform" "wasm"))
    (when-not (tess-ok?)
      (say "installing tesseract.js and its model (npm ci --prefix host/js)")
      (sh! {} "npm" "ci" "--prefix" "host/js" "--no-audit" "--no-fund"))
    (let [need (concat [(str pd "/lib/pdfium.mjs") (str pd "/lib/pdfium.wasm")]
                       (for [f ["tesseract.esm.min.js" "worker.min.js"]] (str nm "/tesseract.js/dist/" f))
                       (for [f ["tesseract-core-relaxedsimd-lstm.wasm.js" "tesseract-core-simd-lstm.wasm.js"]] (str nm "/tesseract.js-core/" f))
                       [(str nm "/@tesseract.js-data/eng/4.0.0_best_int/eng.traineddata.gz")])]
      (doseq [f need :when (not (fs/exists? f))] (die "the vendor set is missing " f)))
    (fs/delete-tree vendor-default)
    (doseq [f ["pdfium.mjs" "pdfium.wasm" "LICENSE"]] (fs/create-dirs (str vendor-default "/pdfium")) (fs/copy (str pd (if (= f "LICENSE") "/" "/lib/") f) (str vendor-default "/pdfium/" f)))
    (fs/create-dirs (str vendor-default "/tesseract/core"))
    (fs/create-dirs (str vendor-default "/tesseract/lang"))
    (doseq [f ["tesseract.esm.min.js" "worker.min.js"]] (fs/copy (str nm "/tesseract.js/dist/" f) (str vendor-default "/tesseract/" f)))
    (doseq [f ["tesseract-core-relaxedsimd-lstm.wasm.js" "tesseract-core-simd-lstm.wasm.js"]] (fs/copy (str nm "/tesseract.js-core/" f) (str vendor-default "/tesseract/core/" f)))
    (fs/copy (str nm "/@tesseract.js-data/eng/4.0.0_best_int/eng.traineddata.gz") (str vendor-default "/tesseract/lang/eng.traineddata.gz"))
    vendor-default))

(defn vendor-dir
  "The vendor directory the stage copies: --vendor DIR, else the pinned set prepared here; nil only with --no-vendor (a local opt-out, refused in CI)."
  []
  (cond (opt "--vendor") (opt "--vendor")
        (flag? "--no-vendor") (do (when (System/getenv "CI") (die "--no-vendor is a local opt-out: CI runs the OCR and render cases"))
                                  nil)
        :else (vendor-prepare!)))

(defn web-stage! [dir]
  (fs/delete-tree dir)
  (fs/create-dirs (str dir "/emon/sdk"))
  (doseq [f (fs/glob "host/js/src" "*.{js,mjs}")] (fs/copy f (str dir "/emon/sdk/" (fs/file-name f))))
  (fs/copy (find-wasm) (str dir "/emon/emon.wasm"))
  (fs/create-dirs (str dir "/samples"))
  (doseq [s web-samples] (fs/copy s (str dir "/samples/" (fs/file-name s))))
  (if-let [v (vendor-dir)]
    (doseq [d ["tesseract" "pdfium"]]
      (when-not (fs/directory? (str v "/" d)) (die v " has no " d "/"))
      (fs/copy-tree (str v "/" d) (str dir "/emon/vendor/" d)))
    ;; the deliberate opt-out: the test reads this marker and skips (loudly) its OCR and render cases; without it a missing engine FAILS
    (spit (str dir "/emon/no-engines") "--no-vendor\n"))
  (say "staged the web backend's files in " dir (when (flag? "--no-vendor") " (NO engines: --no-vendor, the OCR and render cases will be skipped)")))

(defn web-test! []
  (let [pkg (str dart-root "/emon_core")]
    (web-stage! (str pkg "/test/web_stage"))
    (sh! {:dir pkg} "dart" "pub" "get")
    ;; the build hook runs for the host even under -p chrome; the browser needs no native library, so the hook is told to declare none (lib/hook.dart)
    (spit (str pkg "/.dart_tool/emon_native_skip") "")
    (let [r (sh {:dir pkg} "dart" "test" "-p" (or (opt "--platform") "chrome") "test/web")]
      (print (:out r)) (print (:err r)) (flush)
      (if (zero? (:exit r)) (say "  ok   dart test -p chrome test/web" (when (flag? "--no-vendor") " (without the engines)")) (die "the web tests failed")))))

;; ------------------------------------------------------------------------------------------------ main

(cond
  (flag? "--bindings") (bindings! (flag? "--check"))
  (flag? "--packs") (write-or-check! (str dart-root "/emon_core/lib/src/packs.g.dart") (packs-dart) (flag? "--check"))
  (flag? "--sha-table") (let [f (opt "--sha-table")]
                          (spit (str dart-root "/emon_core/lib/src/native_assets.g.dart") (native-table-dart f))
                          (say "wrote host/dart/emon_core/lib/src/native_assets.g.dart"))
  (flag? "--stamp") (stamp! (or (opt "--stamp") (die "usage: bb dart --stamp DIR [--publishable] [--sums SHA256SUMS] [--financial-pack DIR]")) (flag? "--publishable") (opt "--sums") (opt "--financial-pack"))
  (flag? "--web-stage") (web-stage! (or (opt "--web-stage") (die "usage: bb dart --web-stage DIR [--wasm FILE] [--vendor DIR]")))
  (flag? "--web-test") (web-test!)
  (flag? "--analyze") (analyze!)
  (flag? "--test") (test!)
  (flag? "--check") (do (bindings! true)
                        ;; pub.dev warns (and a dry run fails) on a package without README.md or CHANGELOG.md
                        (doseq [p (map :dir packages) f ["README.md" "CHANGELOG.md" "LICENSE"] :when (not (fs/exists? (fs/path dart-root p f)))]
                          (die "host/dart/" p " has no " f " (pub.dev needs it)"))
                        (write-or-check! (str dart-root "/emon_core/lib/src/packs.g.dart") (packs-dart) true)
                        (analyze!))
  :else (die "usage: bb dart --bindings | --packs | --sha-table FILE | --stamp DIR [--publishable] [--sums FILE] | --web-stage DIR | --web-test | --analyze | --test | --check   (see the header of tools/dart.clj)"))
