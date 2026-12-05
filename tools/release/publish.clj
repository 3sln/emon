#!/usr/bin/env bb
;; Publish ONE registry, idempotently (P11.10, D524, D542, D547). The publish workflow calls this once per registry, each in its own job, after
;; verification passed and `bb package --host H` built the core artifact from that commit.
;; The marks artifacts come from the verified release bundle, in dependency order with the core packages.
;;
;;   bb publish crates|npm|nuget|maven|go [--dry-run]
;;   bb publish pub --tag vX.Y.Z --dir DIR [--dry-run]       (pub.yml, K5)
;;   bb publish --self-test
;;
;; Every registry follows the same four steps: (1) the credential it needs is set (it fails before doing anything if not); (2) is this version already
;; there? then it SKIPS and exits 0 (`outcome=already-published`), so a rerun of the whole workflow publishes only what is missing; (3) publish;
;; (4) print `outcome=published`. --dry-run does (1) and (2), then says what it would publish and does not (cargo and npm run their own --dry-run).
;; Each prints the outcome as `outcome=...` and appends it to $GITHUB_OUTPUT. Credentials come from the environment only and are never printed.
;;
;;   crates  CARGO_REGISTRY_TOKEN             cargo publish --locked, from dist/stage/rust (the tree `cargo package` verified)
;;   npm     (none: Trusted Publishing, OIDC) npm publish dist/js/3sln-pdfium-wasm-V.tgz and dist/js/3sln-emon-V.tgz (both, the peer first; each skipped when npm has it)
;;                                            --access public [--provenance in Actions]; prerelease versions get --tag next
;;   nuget   NUGET_API_KEY (short-lived, from NuGet/login via Trusted Publishing; real publish only, a dry run needs none)   dotnet nuget push dist/csharp/Emon.V.nupkg (and .snupkg) --skip-duplicate
;;   maven   MAVEN_CENTRAL_USERNAME, MAVEN_CENTRAL_PASSWORD, MAVEN_GPG_PRIVATE_KEY, MAVEN_GPG_PASSPHRASE
;;           sign the four files for each missing Maven coordinate, zip them together, upload to the Central Portal
;;           (https://central.sonatype.com/api/v1/publisher, publishingType AUTOMATIC) and wait for PUBLISHED or FAILED
;;   pub     (none: pub.dev's automated publishing, GitHub OIDC; the run must be one a TAG PUSH started, `vX.Y.Z`, K5, D885)
;;           download the release's emon-dart-X.Y.Z.tar.gz and SHA256SUMS, check the tree's SHA-256, unpack it and publish its packages in dependency order, each with `dart pub publish --force`
;;           (`flutter pub publish --force` for the two Flutter plugins); a package whose version pub.dev already has is skipped, so a rerun finishes what a failed run left
;;   go      (no registry) GITHUB_TOKEN or a pushing checkout: commit dist/stage/go/tree/go as go/ on a TAG-ONLY commit on top of HEAD and push the tag go/vV
;;           (D542); the Go proxy learns of it on first request, and this asks it once
(require '[archives :as archives]
         '[babashka.fs :as fs]
         '[babashka.http-client :as http]
         '[cheshire.core :as json]
         '[clojure.edn :as edn]
         '[clojure.java.io :as io]
         '[clojure.string :as str]
         '[release.lib :as rl])

(def ua {"User-Agent" "emon-release-tools (https://github.com/3sln/emon)"})
(def publisher-root (-> *file* fs/absolutize fs/parent fs/parent fs/parent))
(defn- version [] (:version (edn/read-string (slurp "version.edn"))))
(defn- say [& xs] (println (apply str xs)))
(defn- outcome! [o] (rl/write-output! "outcome" o))

;; ---------------------------------------------------------------------------------------------------- pure parts
(def needs
  {"crates" ["CARGO_REGISTRY_TOKEN"]
   ;; npm authenticates by Trusted Publishing: the workflow's OIDC token (id-token: write), no stored secret.
   "npm" []
   ;; NUGET_API_KEY is a short-lived key (about an hour) that NuGet/login mints from nuget.org Trusted Publishing (OIDC) in the publish job; it is not a stored secret.
   "nuget" ["NUGET_API_KEY"]
   ;; MAVEN_GPG_PASSPHRASE is optional (set it when the key has one; tools/release/gpg_key.clj sets or deletes it).
   "maven" ["MAVEN_CENTRAL_USERNAME" "MAVEN_CENTRAL_PASSWORD" "MAVEN_GPG_PRIVATE_KEY"]
   "go" []})

(defn gpg-sign-args
  "The gpg arguments that detach-sign file f with key fpr; a passphrase is fed on fd 0 only when one is set."
  [passphrase fpr f]
  (into ["gpg" "--batch" "--yes" "--pinentry-mode" "loopback"]
        (concat (when-not (str/blank? passphrase) ["--passphrase-fd" "0"])
                ["-u" fpr "--armor" "--detach-sign" f])))

(defn missing-env "The names in `names` that `env` (a map) does not set to something non-blank." [names env]
  (vec (remove #(not (str/blank? (get env %))) names)))

;; ---------------------------------------------------------------------------------------------------- pub.dev (K5)
(def pub-packages
  "The Dart packages in dependency order: each depends only on packages before it (a self-test reads the pubspecs and holds it). `flutter?`: published with `flutter pub publish`."
  [{:name "emon_core"} {:name "emon_marks"} {:name "emon_marks_financial"}
   {:name "emon_ocr_tesseract"} {:name "emon_ocr_ppocr"} {:name "emon_ocr_vision"} {:name "emon_ocr_winocr"}
   {:name "emon_ocr_mlkit" :flutter? true} {:name "emon"} {:name "emon_flutter" :flutter? true}])

(defn pub-version-url "pub.dev's answer about one version of one package: 200 when it exists, 404 when not." [pkg v] (str "https://pub.dev/api/packages/" pkg "/versions/" v))

(defn pub-tag->version "v0.3.0-preview.1 -> 0.3.0-preview.1; nil when it is not such a tag." [tag]
  (second (re-matches #"v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)" (str tag))))

(defn pub-deps
  "The `emon*` packages a pubspec's text depends on (its `dependencies:` section only: not dev_dependencies, not the hooks)."
  [pubspec]
  (let [lines (str/split-lines (str pubspec))
        section (->> lines (drop-while #(not= "dependencies:" %)) rest (take-while #(or (str/blank? %) (str/starts-with? % " "))))]
    (set (for [l section :let [[_ n] (re-matches #"  (emon\w*):.*" l)] :when n] n))))

(defn pub-order-problems
  "Packages of `order` (names) that depend on one that comes later, or on one that is not in it. deps: name -> set of the emon packages it depends on."
  [order deps]
  (let [pos (zipmap order (range))]
    (vec (for [p order, d (get deps p) :when (not (and (contains? pos d) (< (pos d) (pos p))))]
           (str p " depends on " d (if (contains? pos d) ", which is published after it" ", which is not published"))))))

(defn sums-hash "The hash SHA256SUMS lists for a file name, or nil." [sums name]
  (some (fn [l] (let [[h n] (str/split (str/trim l) #"\s+\*?" 2)] (when (and n (= n name)) h))) (str/split-lines (str sums))))

(def pub-dep-poll-ms "How often a package waits for its dependencies to show on pub.dev." 30000)
(def pub-dep-polls "Polls before giving up: 30 pauses of 30s, 15 minutes (pub.dev: \"it may take up-to 10 minutes\" before an uploaded version is available)." 30)

(defn pub-has-version?
  "Does the body of pub.dev's /api/packages/<pkg> list version v?"
  [body v]
  (boolean (some #{v} (map :version (:versions (try (json/parse-string (str body) true) (catch Exception _ nil)))))))

(defn pub-wait-deps
  "Polls until every package of `deps` shows version v on pub.dev. fetch: url -> {:status :body}; sleep!: ms -> nil; say!: string -> nil.
  Returns [] when all are there, else the names still missing after `polls` pauses of `poll-ms`."
  [{:keys [deps v fetch sleep! say! poll-ms polls] :or {poll-ms pub-dep-poll-ms polls pub-dep-polls}}]
  (loop [n 0]
    (let [missing (vec (remove #(let [r (fetch (str "https://pub.dev/api/packages/" %))] (and (= 200 (:status r)) (pub-has-version? (:body r) v))) (sort deps)))]
      (cond (empty? missing) []
            (>= n polls) missing
            :else (do (say! (str "  waiting " (quot poll-ms 1000) "s for pub.dev to serve " (str/join ", " missing) " " v " (" (inc n) "/" polls ")"))
                      (sleep! poll-ms)
                      (recur (inc n)))))))

(defn pub-wait-resolves
  "Polls until resolves? (no args -> boolean: does `pub get` of the package resolve against pub.dev?) is true. pub.dev's JSON API can list a new version
  minutes before the resolver sees it (0.3.0-preview.3: emon_ocr_winocr was listed at once, yet `pub publish` of emon failed to resolve it 8s later), so the
  resolver itself is the last check. Returns true when it resolves, false after `polls` pauses of `poll-ms`."
  [{:keys [resolves? sleep! say! what poll-ms polls] :or {poll-ms pub-dep-poll-ms polls pub-dep-polls}}]
  (loop [n 0]
    (cond (resolves?) true
          (>= n polls) false
          :else (do (say! (str "  waiting " (quot poll-ms 1000) "s for pub's resolver to see " what " (" (inc n) "/" polls ")"))
                    (sleep! poll-ms)
                    (recur (inc n))))))

(defn crates-url [artifact v] (str "https://crates.io/api/v1/crates/" artifact "/" v))
(defn nuget-index-url [artifact] (str "https://api.nuget.org/v3-flatcontainer/" (str/lower-case artifact) "/index.json"))
(defn maven-pom-url [artifact v] (str "https://repo1.maven.org/maven2/com/3sln/" artifact "/" v "/" artifact "-" v ".pom"))
(def central "https://central.sonatype.com/api/v1/publisher")

(defn nuget-has?
  "Does the flat-container index (JSON text or nil) list version v? NuGet lower-cases versions."
  [index-json v]
  (boolean (when index-json (some #{(str/lower-case v)} (map str/lower-case (:versions (json/parse-string index-json true)))))))

(defn npm-has? "`npm view PKG@V version` printed this: is the version there?" [out v] (= v (str/trim (str out))))

(defn prerelease? [v] (boolean (re-find #"-" v)))

(defn npm-args
  "npm publish arguments for a tarball. provenance? only in Actions with an OIDC token (the workflow grants id-token: write)."
  [tgz v provenance? userconfig]
  (vec (concat ["publish" tgz "--access" "public" (str "--userconfig=" userconfig)]
               (when provenance? ["--provenance"])
               (when (prerelease? v) ["--tag" "next"]))))

(defn central-auth "The Portal's bearer token: base64(user:password)." [user pass]
  (str "Bearer " (.encodeToString (java.util.Base64/getEncoder) (.getBytes (str user ":" pass) "UTF-8"))))

(defn central-state
  "Interpret a status response body (JSON text): :published :failed or :wait, with the Portal's own words."
  [body]
  (let [m (try (json/parse-string body true) (catch Exception _ {}))
        s (:deploymentState m)]
    {:state (case s "PUBLISHED" :published "FAILED" :failed :wait) :portal s :errors (:errors m)}))

(defn gpg-key-text
  "The key as armored text. MAVEN_GPG_PRIVATE_KEY may be the armored key itself or its base64 (a one-line secret)."
  [s]
  (let [t (str/trim (str s))]
    (if (str/starts-with? t "-----BEGIN")
      (str t "\n")
      (try (String. (.decode (java.util.Base64/getMimeDecoder) t) "UTF-8") (catch Exception _ t)))))

(defn parse-fingerprint "The first secret key's fingerprint from `gpg --list-secret-keys --with-colons`." [out]
  (second (re-find #"(?m)^sec[^\n]*\n(?:[^\n]*\n)*?fpr:+([0-9A-F]{40}):" (str out))))

(defn hex [^bytes bs] (apply str (map #(format "%02x" (bit-and % 0xff)) bs)))
(defn digest-hex [alg ^java.io.File f]
  (hex (.digest (doto (java.security.MessageDigest/getInstance alg) (.update (java.nio.file.Files/readAllBytes (.toPath f)))))))

(defn go-tag [v] (str "go/v" v))
(defn go-decision
  "What to do about the Go tag. remote: the sha the tag has on the remote or nil; parent: that commit's first parent (known only if remote); head: the verified commit; valid-tree?: changes confined to go/ and workflows, including legacy go-only tags."
  [{:keys [remote parent head valid-tree?]}]
  (cond (nil? remote) :create
        (and (= parent head) valid-tree?) :exists
        :else :conflict))

(defn go-shape? [paths]
  (and (some #(str/starts-with? % "go/") paths)
       (every? #(or (str/starts-with? % "go/") (str/starts-with? % ".github/workflows/")) paths)))

(defn go-commit! "Build an isolated index; never move HEAD or alter the checkout/index." [dir head default-tip module v]
  (let [tmp (fs/create-temp-dir {:prefix "emon-go-"})
        opts {:dir dir :extra-env {"GIT_INDEX_FILE" (str (fs/path tmp "index"))}}
        git! (fn [& args] (str/trim (:out (apply rl/run! opts "git" args))))]
    (try
      (fs/copy-tree module (fs/path tmp "go"))
      (git! "read-tree" head)
      (git! "rm" "-r" "--cached" "--ignore-unmatch" ".github/workflows")
      (git! "read-tree" "--prefix=.github/workflows/" (str default-tip ":.github/workflows"))
      (git! (str "--work-tree=" tmp) "add" "-f" "go")
      (git! "-c" "user.name=github-actions[bot]" "-c" "user.email=41898282+github-actions[bot]@users.noreply.github.com"
            "commit-tree" (git! "write-tree") "-p" head "-m" (str "go module " v " (tag-only commit)"))
      (finally (fs/delete-tree tmp)))))

;; ---------------------------------------------------------------------------------------------------- helpers
(defn- check-env! [registry dry?]
  ;; nuget's key is minted by NuGet/login only in a real publish; a dry run has none and needs none
  (let [names (if (and dry? (= registry "nuget")) [] (needs registry))
        miss (missing-env names (System/getenv))]
    (doseq [n names] (say "  " (if (some #{n} miss) "MISSING" "set    ") " " n))
    (when (seq miss)
      (rl/die 1 (str "bb publish " registry ": " (str/join ", " miss) " is not set. Create it as a repository secret (docs/releasing.md)"
                     (when dry? " -- the dry run fails on it so you find out before a release does"))))))

(defn- http-get [url] (try (http/get url {:throw false :headers ua :timeout 30000}) (catch Exception e {:status nil :body (ex-message e)})))

(defn- must-exist [f what] (when-not (fs/exists? f) (rl/die 1 (str "bb publish: " f " does not exist (" what "); run `bb package --host H` first"))))

(defn- run-live! "Run, echoing the tail of the output; die on failure." [opts & cmd]
  (let [r (apply rl/run opts cmd)]
    (when-not (str/blank? (:out r)) (println (str/trim (:out r))))
    (when-not (str/blank? (:err r)) (println (str/trim (:err r))))
    r))

(def marks-sums "financial-marks-SHA256SUMS")
(def marks-provenance "financial-model-inputs.json")

(defn- download-marks! [v dir packages]
  (let [tag (str "v" v)
        repo (rl/repo)
        download (fn [names]
                   (apply rl/run! "gh" "release" "download" tag "--repo" repo "--dir" (str dir)
                          (mapcat #(vector "--pattern" %) names)))
        assets (-> (rl/run! "gh" "release" "view" tag "--repo" repo "--json" "assets")
                   :out (json/parse-string true) :assets)]
    (if (some #(= marks-sums (:name %)) assets)
      (download (into [marks-sums marks-provenance] packages))
      ;; Preview.7 already shipped with one ZIP. Extract only the selected registry packages.
      (let [name (str "emon-financial-marks-" v ".zip")]
        (download [name])
        (with-open [zip (java.util.zip.ZipFile. (str (fs/path dir name)))]
          (doseq [[entry target] (concat [["SHA256SUMS" marks-sums] [marks-provenance marks-provenance]]
                                         (map #(vector % %) packages))]
            (if-let [file (.getEntry zip entry)]
              (with-open [stream (.getInputStream zip file)]
                (io/copy stream (io/file (str (fs/path dir target)))))
              (rl/die 1 "missing verified marks artifact" entry))))))))

(defn- marks-files! [v packages]
  ;; Tags predating the add-ons can still retry their core registries.
  (when (and (= "1" (System/getenv "EMON_PUBLISH_MARKS"))
             (fs/regular-file? "release/financial-model/manifest.json"))
    (let [temp (or (System/getenv "RUNNER_TEMP") (rl/die 1 "missing RUNNER_TEMP for the verified marks artifacts"))
          dir (fs/path temp "verified-financial-marks")]
      (when (= "1" (System/getenv "EMON_MARKS_RETRY"))
        (fs/create-dirs dir)
        (download-marks! v dir packages))
      (let [sums (slurp (str (fs/path dir marks-sums)))
            pins (json/parse-string (slurp (str (fs/path dir marks-provenance))) true)
            sha (rl/head-sha)]
        (when-not (and (= sha (:source_sha pins))
                       (= (sums-hash sums marks-provenance)
                          (digest-hex "SHA-256" (io/file (str (fs/path dir marks-provenance))))))
          (rl/die 1 "marks provenance does not match this commit or the checksum list"))
        (doseq [name ["manifest.json" "weights.i8"]]
          (when-not (= (get pins (keyword name))
                       (digest-hex "SHA-256" (io/file "release" "financial-model" name)))
            (rl/die 1 "the marks artifacts were built with a different model:" name)))
        (mapv (fn [name]
                (let [file (str (fs/path dir name))]
                  (must-exist file "the verified marks artifact")
                  (when-not (= (sums-hash sums name) (digest-hex "SHA-256" (io/file file)))
                    (rl/die 1 "bad checksum for marks artifact" name))
                  file))
              packages)))))

(defn publish-outcome [outcomes]
  (cond (some #{"published"} outcomes) "published"
        (some #{"dry-run"} outcomes) "dry-run"
        :else "already-published"))

;; ---------------------------------------------------------------------------------------------------- crates.io
(defn- crates-one [artifact v dry? prepare]
  (let [st (:status (http-get (crates-url artifact v)))]
    (cond
      (= 200 st) (do (say artifact " " v " is already on crates.io: skipped") "already-published")
      (and st (not= 404 st)) (rl/die 1 "crates.io answered HTTP" st "when asked about" artifact v)
      :else (let [{:keys [manifest config]} (prepare)
                  args (concat (when config ["--config" config]) ["publish" "--locked" "--manifest-path" manifest]
                               (when dry? ["--dry-run"]))
                  r (apply run-live! {} "cargo" args)]
              (cond (zero? (:exit r)) (if dry? "dry-run" "published")
                    (re-find #"already (exists|uploaded)" (str (:err r) (:out r))) "already-published"
                    :else (rl/die 1 "cargo publish failed for" artifact))))))

(defn- prepare-marks-crate! [crate v dry?]
  (let [dir (fs/create-temp-dir {:prefix "emon-marks-crate-"})
        manifest (str (fs/path dir (str "emon-financial-marks-" v) "Cargo.toml"))]
    (archives/untar! crate dir)
    (must-exist manifest "the verified marks crate manifest")
    ;; Preview.7 predated registry publishing. Preserve the verified source and model.
    (when (= "0.3.0-preview.7" v)
      (let [text (slurp manifest)]
        (when (str/includes? text "publish = false")
          (spit manifest (str/replace-first text "publish = false" "publish = [\"crates-io\"]")))))
    (if dry?
      {:manifest manifest
       :config (str "patch.crates-io.emon.path=" (json/generate-string (str (fs/absolutize "dist/stage/rust"))))}
      (do
        ;; Replace the verification build's patched core lock entry with the real registry dependency.
        (rl/run! "cargo" "metadata" "--format-version" "1" "--manifest-path" manifest)
        {:manifest manifest}))))

(defn crates [dry?]
  (let [v (version)
        manifest "dist/stage/rust/Cargo.toml"]
    (check-env! "crates" dry?)
    (must-exist manifest "the staged crate")
    (let [[crate] (marks-files! v [(str "emon-financial-marks-" v ".crate")])
          core (crates-one "emon" v dry? (constantly {:manifest manifest}))]
      (outcome! (publish-outcome (cond-> [core]
                                  crate (conj (crates-one "emon-financial-marks" v dry? #(prepare-marks-crate! crate v dry?)))))))))

;; ---------------------------------------------------------------------------------------------------- npm
;; TWO PACKAGES (D553): @3sln/emon and its optional peer @3sln/pdfium-wasm (pdfium's WebAssembly build), both at version.edn's version, each built by
;; `bb package --host js` into dist/js/. The peer goes first, so that @3sln/emon never names a version that is not there; each is skipped when its version
;; is already on npm, so a rerun publishes what is missing.
(defn npm-packages "[[package-name tarball] ...] for version v, in publishing order." [v]
  [["@3sln/pdfium-wasm" (str "dist/js/3sln-pdfium-wasm-" v ".tgz")] ["@3sln/emon" (str "dist/js/3sln-emon-" v ".tgz")]
   ["@3sln/emon-ppocr" (str "dist/js-ppocr/3sln-emon-ppocr-" v ".tgz")]])

(defn- npm-one "Publish one package's tarball unless npm has its version; returns the outcome string." [pkg tgz v dry?]
  (let [view (rl/run "npm" "view" (str pkg "@" v) "version" "--registry" "https://registry.npmjs.org")]
    (if (npm-has? (:out view) v)
      (do (say pkg "@" v " is already on npm: skipped") "already-published")
      (let [rc (str (fs/path (fs/create-temp-dir {:prefix "emon-npm-"}) "npmrc"))
            _ (spit rc "registry=https://registry.npmjs.org/\n") ; no token: npm uses the OIDC Trusted Publisher in Actions
            prov? (and (= "true" (System/getenv "GITHUB_ACTIONS")) (not (str/blank? (System/getenv "ACTIONS_ID_TOKEN_REQUEST_URL"))))
            args (cond-> (npm-args tgz v prov? rc) dry? (conj "--dry-run"))]
        (say "npm " (str/join " " (map #(if (= % (str "--userconfig=" rc)) "--userconfig=<private npmrc>" %) args)) (when-not prov? "   (no OIDC token: published WITHOUT provenance)"))
        (let [r (apply run-live! {} "npm" args)]
          (cond (zero? (:exit r)) (do (say (if dry? "npm dry run ok" (str "published " pkg "@" v))) (if dry? "dry-run" "published"))
                (re-find #"cannot publish over|previously published" (str (:err r) (:out r))) (do (say "npm says it has it: skipped") "already-published")
                :else (rl/die 1 (str "npm publish of " pkg " failed"))))))))

(defn npm [dry?]
  (let [v (version)
        names ["emon-marks" "emon-marks-financial"]
        files (marks-files! v (mapv #(str "3sln-" % "-" v ".tgz") names))
        pkgs (into (npm-packages v) (map vector (map #(str "@3sln/" %) names) files))]
    (check-env! "npm" dry?)
    (doseq [[_ tgz] pkgs] (must-exist tgz "the npm tarball"))
    (outcome! (publish-outcome (mapv (fn [[pkg tgz]] (npm-one pkg tgz v dry?)) pkgs)))))

;; ---------------------------------------------------------------------------------------------------- NuGet
(defn- nuget-one [artifact pkgs v dry?]
  (doseq [p pkgs] (must-exist p "the NuGet package"))
  (let [{st :status body :body} (http-get (nuget-index-url artifact))]
    (cond
      (and (= 200 st) (nuget-has? body v)) (do (say artifact " " v " is already on NuGet: skipped") "already-published")
      (and st (not (#{200 404} st))) (rl/die 1 "NuGet answered HTTP" st "when asked about" artifact)
      dry? (do (say "[dry run] would: dotnet nuget push " (str/join " and " pkgs) " --skip-duplicate") "dry-run")
      :else (do (doseq [p pkgs]
                  (let [r (run-live! {:extra-env {"DOTNET_CLI_TELEMETRY_OPTOUT" "1" "DOTNET_NOLOGO" "1"}}
                                     "dotnet" "nuget" "push" p "--api-key" (System/getenv "NUGET_API_KEY") "--source" "https://api.nuget.org/v3/index.json" "--skip-duplicate")]
                    (when-not (zero? (:exit r)) (rl/die 1 "dotnet nuget push failed for" p))))
                (say "pushed " artifact " " v " to NuGet (it appears in the index in a few minutes)")
                "published"))))

(defn nuget [dry?]
  (check-env! "nuget" dry?)
  (let [v (version)
        core [(str "dist/csharp/Emon." v ".nupkg") (str "dist/csharp/Emon." v ".snupkg")]
        marks (marks-files! v [(str "Emon.Marks.Financial." v ".nupkg")])]
    (outcome! (publish-outcome (cond-> [(nuget-one "Emon" core v dry?)]
                                marks (conj (nuget-one "Emon.Marks.Financial" marks v dry?)))))))

;; ---------------------------------------------------------------------------------------------------- Maven Central
(defn- prepare-legacy-marks-pom! [mroot v]
  ;; The preview.7 local Maven bundle predated Central's publication metadata.
  (let [pom (str (fs/path mroot "com" "3sln" "emon-marks-financial" v (str "emon-marks-financial-" v ".pom")))
        text (slurp pom)]
    (when-not (str/includes? text "<licenses>")
      (let [template (slurp (str (fs/path publisher-root "release/pkg/java-financial-marks/pom.xml")))
            metadata (re-find #"(?s)<url>https://github\.com/3sln/emon</url>.*?</scm>" template)]
        (when-not metadata (rl/die 1 "missing Maven marks publication metadata"))
        (spit pom (str/replace-first text "</description>" (str "</description>\n  " metadata)))
        (doseq [[alg ext] [["MD5" ".md5"] ["SHA-1" ".sha1"] ["SHA-256" ".sha256"]]]
          (spit (str pom ext) (digest-hex alg (io/file pom))))))))

(defn- sign-and-bundle!
  "Sign the selected artifacts and zip their repository tree as one Central deployment."
  [work v pending]
  (let [mroot (fs/path work "maven")
        _ (doseq [[_ archive] pending] (fs/unzip archive mroot))
        _ (when (and (= "0.3.0-preview.7" v) (some #(= "emon-marks-financial" (first %)) pending))
            (prepare-legacy-marks-pom! mroot v))
        files (for [[artifact] pending
                    suffix [".jar" ".pom" "-sources.jar" "-javadoc.jar"]]
                (str (fs/path mroot "com" "3sln" artifact v (str artifact "-" v suffix))))
        home (str (fs/create-dir (fs/path work "gnupg")))
        env {"GNUPGHOME" home}]
    (run! #(must-exist % "a Maven artifact") files)
    (fs/set-posix-file-permissions home "rwx------")
    (let [imp (rl/run {:in (gpg-key-text (System/getenv "MAVEN_GPG_PRIVATE_KEY")) :extra-env env} "gpg" "--batch" "--import")]
      (when-not (zero? (:exit imp)) (rl/die 1 "gpg could not import MAVEN_GPG_PRIVATE_KEY:" (str/trim (:err imp)))))
    (let [fpr (parse-fingerprint (:out (rl/run! {:extra-env env} "gpg" "--batch" "--list-secret-keys" "--with-colons")))]
      (when-not fpr (rl/die 1 "gpg: no secret key in MAVEN_GPG_PRIVATE_KEY"))
      (say "signing with key " (subs fpr 24))
      (doseq [f files]
        (fs/delete-if-exists (str f ".asc"))
        (let [pass (System/getenv "MAVEN_GPG_PASSPHRASE")
              r (apply rl/run {:in (if (str/blank? pass) "" (str pass "\n")) :extra-env env}
                       (gpg-sign-args pass fpr f))]
          (when-not (zero? (:exit r)) (rl/die 1 "gpg could not sign" f ":" (str/trim (:err r))))
          (doseq [[alg ext] [["MD5" ".md5"] ["SHA-1" ".sha1"] ["SHA-256" ".sha256"]]]
            (spit (str f ".asc" ext) (digest-hex alg (io/file (str f ".asc"))))))))
    (fs/delete-tree home)
    (let [bundle (str (fs/path work (str "emon-" v "-bundle-signed.zip")))]
      (archives/zip! bundle mroot "com")
      bundle)))

(defn- central-upload! [bundle v]
  (let [auth (central-auth (System/getenv "MAVEN_CENTRAL_USERNAME") (System/getenv "MAVEN_CENTRAL_PASSWORD"))
        r (http/post (str central "/upload?name=" (java.net.URLEncoder/encode (str "emon-" v) "UTF-8") "&publishingType=AUTOMATIC")
                     {:throw false :headers (assoc ua "Authorization" auth)
                      :multipart [{:name "bundle" :content (io/file bundle) :file-name (str "emon-" v "-bundle.zip")}]})]
    (when-not (= 201 (:status r)) (rl/die 1 (str "the Central Portal refused the upload: HTTP " (:status r) " " (str/trim (str (:body r))))))
    [auth (str/trim (:body r))]))

(defn- central-wait! [auth id]
  (loop [n 0]
    (let [r (http/post (str central "/status?id=" id) {:throw false :headers (assoc ua "Authorization" auth)})
          {:keys [state portal errors]} (central-state (str (:body r)))]
      (say "  deployment " id ": " (or portal (str "HTTP " (:status r))))
      (case state
        :published :ok
        :failed (rl/die 1 (str "the Central Portal rejected deployment " id ": " (json/generate-string errors)))
        (if (< n 160) (do (Thread/sleep 15000) (recur (inc n)))
            (rl/die 1 (str "the Central Portal is still validating deployment " id " after 40 minutes; check https://central.sonatype.com/publishing/deployments, then re-run (it will not upload twice if the version appears)")))))))

(defn maven [dry?]
  (let [v (version)]
    (check-env! "maven" dry?)
    (let [[marks] (marks-files! v [(str "emon-marks-financial-" v "-bundle.zip")])
          artifacts (cond-> [["emon" (str "dist/java/emon-" v "-bundle.zip")]]
                      marks (conj ["emon-marks-financial" marks]))
          pending (filterv (fn [[artifact archive]]
                             (must-exist archive "the Maven bundle")
                             (let [st (:status (http-get (maven-pom-url artifact v)))]
                               (cond
                                 (= 200 st) (do (say "com.3sln:" artifact ":" v " is already on Maven Central: skipped") false)
                                 (and st (not= 404 st)) (rl/die 1 "Maven Central answered HTTP" st "for" artifact)
                                 :else true)))
                           artifacts)]
      (cond
        (empty? pending) (outcome! "already-published")
        dry? (do (say "[dry run] would sign and submit one Maven Central deployment for: " (str/join ", " (map first pending)))
                 (outcome! "dry-run"))
        :else (let [work (fs/create-temp-dir {:prefix "emon-maven-upload-"})]
                (try
                  (let [bundle (sign-and-bundle! work v pending)
                        [auth id] (central-upload! bundle v)]
                    (say "uploaded; deployment id " id)
                    (central-wait! auth id)
                    (say "published " (str/join ", " (map first pending)) " " v " to Maven Central")
                    (outcome! "published"))
                  (finally (fs/delete-tree work))))))))

;; ---------------------------------------------------------------------------------------------------- pub.dev
(defn pub [dry? {:keys [tag dir]}]
  (let [v (or (pub-tag->version tag) (rl/die 2 "bb publish pub: --tag must be vX.Y.Z, the tag that started this run"))
        _ (when-not (= v (version)) (rl/die 1 (str "bb publish pub: the tag is for " v " but version.edn at this commit says " (version) ": the tag must point at the release commit")))
        dir (or dir (rl/die 2 "bb publish pub: --dir is required"))
        asset (str "emon-dart-" v ".tar.gz")
        rel (str "v" v)]
    (say "pub.dev: emon-dart " v " from release " rel)
    (fs/create-dirs dir)
    (run-live! {} "gh" "release" "download" rel "--repo" (rl/repo) "--pattern" asset "--pattern" "SHA256SUMS" "--dir" dir "--clobber")
    (let [listed (sums-hash (slurp (str dir "/SHA256SUMS")) asset)
          got (digest-hex "SHA-256" (io/file (str dir "/" asset)))]
      (when-not listed (rl/die 1 (str "bb publish pub: SHA256SUMS of " rel " does not list " asset)))
      (when-not (= listed got) (rl/die 1 (str "bb publish pub: " asset " is " got ", not the " listed " SHA256SUMS lists: refusing to publish it")))
      (say "  " asset " matches SHA256SUMS (" (subs got 0 16) "...)"))
    (archives/untar! (str dir "/" asset) dir)
    (let [tree (str dir "/emon-dart-" v)
          results (doall
                   (for [{:keys [name flutter?]} pub-packages]
                     (let [st (:status (http-get (pub-version-url name v)))
                           pkg-dir (str tree "/" name)]
                       (when-not (fs/exists? (str pkg-dir "/pubspec.yaml")) (rl/die 1 (str "bb publish pub: " asset " has no package " name)))
                       (cond
                         (= 200 st) (do (say "  " name " " v " is already on pub.dev: skipped") [name :skipped])
                         (not= 404 st) (rl/die 1 (str "pub.dev answered HTTP " st " for " name " " v))
                         dry? (do (say "  [dry run] would publish " name " " v " (" (if flutter? "flutter" "dart") " pub publish --force)") [name :dry-run])
                         :else
                         (let [cmd [(if flutter? "flutter" "dart") "pub" "publish" "--force"]
                               ;; Flutter's post-get work reads the generated package config, even on a dry run.
                               ;; Use a normal get in the temporary extraction for Flutter packages.
                               resolve-cmd (if flutter? ["flutter" "pub" "get"] ["dart" "pub" "get" "--dry-run"])
                               deps (pub-deps (slurp (str pkg-dir "/pubspec.yaml")))
                               missing (pub-wait-deps {:deps deps :v v :fetch http-get :sleep! #(Thread/sleep (long %)) :say! println})]
                           (when (seq missing)
                             (rl/die 1 (str "bb publish pub: " name " " v " needs " (str/join ", " missing) " " v " on pub.dev, which did not show it within " (quot (* pub-dep-poll-ms pub-dep-polls) 60000)
                                            " minutes of polling. Packages before it are published; re-run this job: they are skipped.")))
                           (when (and (seq deps)
                                      (not (pub-wait-resolves {:what (str (str/join ", " (sort deps)) " " v)
                                                               :resolves? #(zero? (:exit (apply rl/run {:dir pkg-dir} resolve-cmd)))
                                                               :sleep! #(Thread/sleep (long %)) :say! println})))
                             (rl/die 1 (str "bb publish pub: " name " " v " does not resolve its dependencies (" (str/join ", " (sort deps)) " " v ") on pub.dev after "
                                            (quot (* pub-dep-poll-ms pub-dep-polls) 60000) " minutes. Packages before it are published; re-run this job: they are skipped.")))
                           (let [r (apply run-live! {:dir pkg-dir} cmd)]
                             (if (zero? (:exit r))
                               (do (say "  published " name " " v) [name :published])
                               (rl/die 1 (str "bb publish pub: " name " " v " was not published (exit " (:exit r) "). Packages before it are published; re-run this job: they are skipped."))))))))) ]
      (outcome! (cond dry? "dry-run" (every? #{:skipped} (map second results)) "already-published" :else "published")))))

;; ---------------------------------------------------------------------------------------------------- Go
(defn go [dry?]
  (let [v (version) tag (go-tag v) tree "dist/stage/go/tree/go" head (rl/head-sha)]
    (must-exist (str tree "/go.mod") "the assembled Go module")
    (when (fs/exists? "go") (rl/die 1 "bb publish go: ./go exists in the checkout; the module tree is committed as go/ and must not collide"))
    (let [ls (str/trim (:out (rl/git! "ls-remote" "origin" (str "refs/tags/" tag) (str "refs/tags/" tag "^{}"))))
          remote (when-not (str/blank? ls)
                   (let [rows (map #(str/split % #"\s+") (str/split-lines ls))]
                     (first (or (seq (for [[sha ref] rows :when (str/ends-with? ref "^{}")] sha)) (map first rows)))))
          parent (when remote
                   (rl/git! "fetch" "--no-tags" "origin" (str "+refs/tags/" tag ":refs/tags/" tag))
                   (let [r (rl/git "rev-parse" (str "refs/tags/" tag "^{commit}^"))] (when (zero? (:exit r)) (str/trim (:out r)))))]
      (say "the Go module is github.com/3sln/emon/go, tag " tag)
      (case (go-decision {:remote remote :parent parent :head head
                          :valid-tree? (when remote
                                         (go-shape? (str/split-lines (:out (rl/git! "diff-tree" "--no-commit-id" "--name-only" "-r" head remote)))))})
        :exists (do (say tag " already exists on the remote, as a tag-only commit on " head ": skipped") (outcome! "already-published"))
        :conflict (rl/die 1 (str tag " exists on the remote (" remote ") but is not a tag-only commit on " head ". A Go version is permanent once the proxy has it; release the next version."))
        :create (if dry?
                  (do (say "[dry run] would: assemble " tree " as go/ with default-branch workflows, in an isolated index on top of " head ", tag " tag " and push the tag only") (outcome! "dry-run"))
                  (let [default (str/trim (:out (rl/git! "ls-remote" "--symref" "origin" "HEAD")))
                        branch (second (re-find #"(?m)^ref: refs/heads/([^\s]+)\s+HEAD" default))
                        _ (when-not branch (rl/die 1 "Cannot discover origin's default branch"))
                        _ (rl/git! "fetch" "--no-tags" "origin" (str "+refs/heads/" branch ":refs/remotes/origin/" branch))
                        commit (go-commit! (str (fs/cwd)) head (str "refs/remotes/origin/" branch) (str (fs/absolutize tree)) v)]
                      (rl/git! "tag" tag commit)
                      (rl/git! "push" "origin" (str "refs/tags/" tag))
                      (say "pushed " tag)
                      ;; tell the proxy now (best effort): it learns on the first request, and the first request should be ours
                      (let [url (str "https://proxy.golang.org/github.com/3sln/emon/go/@v/v" v ".info")]
                        (loop [n 0]
                          (let [st (:status (http-get url))]
                            (cond (= 200 st) (say "proxy.golang.org has " tag)
                                  (< n 3) (do (Thread/sleep 10000) (recur (inc n)))
                                  :else (say "NOTE proxy.golang.org answered HTTP " st " (not yet; it fetches on the first `go get`)")))))
                      (outcome! "published")))))))

;; ---------------------------------------------------------------------------------------------------- self-test
(defn self-test []
  (let [[t! done!] (rl/selftest-runner)]
    (t! "missing-env names the blank and absent ones" (= ["B" "C"] (missing-env ["A" "B" "C"] {"A" "x" "B" "  "})))
    (t! "every registry has a credential list; go needs none" (and (= 5 (count needs)) (empty? (needs "go"))))
    (t! "maven needs three secrets; the passphrase is optional"
        (= #{"MAVEN_CENTRAL_USERNAME" "MAVEN_CENTRAL_PASSWORD" "MAVEN_GPG_PRIVATE_KEY"} (set (needs "maven"))))
    (t! "gpg reads a passphrase only when one is set"
        (and (not (some #{"--passphrase-fd"} (gpg-sign-args "" "F" "a.jar")))
             (not (some #{"--passphrase-fd"} (gpg-sign-args nil "F" "a.jar")))
             (some #{"--passphrase-fd"} (gpg-sign-args "pw" "F" "a.jar"))))
    (t! "the marks crates url" (= "https://crates.io/api/v1/crates/emon-financial-marks/0.1.0" (crates-url "emon-financial-marks" "0.1.0")))
    (t! "the maven pom url" (= "https://repo1.maven.org/maven2/com/3sln/emon/0.1.0/emon-0.1.0.pom" (maven-pom-url "emon" "0.1.0")))
    (t! "the marks Maven pom url" (= "https://repo1.maven.org/maven2/com/3sln/emon-marks-financial/0.1.0/emon-marks-financial-0.1.0.pom"
                                   (maven-pom-url "emon-marks-financial" "0.1.0")))
    (t! "the marks NuGet index uses its own lower-case package ID"
        (= "https://api.nuget.org/v3-flatcontainer/emon.marks.financial/index.json" (nuget-index-url "Emon.Marks.Financial")))
    (t! "nuget index: version present" (nuget-has? "{\"versions\":[\"0.0.9\",\"0.1.0\"]}" "0.1.0"))
    (t! "nuget index: version absent" (not (nuget-has? "{\"versions\":[\"0.0.9\"]}" "0.1.0")))
    (t! "nuget index: no body (never published)" (not (nuget-has? nil "0.1.0")))
    (t! "nuget index compares lower-case" (nuget-has? "{\"versions\":[\"0.1.0-RC.1\"]}" "0.1.0-rc.1"))
    (t! "npm view: the version is there" (npm-has? "0.1.0\n" "0.1.0"))
    (t! "npm view: empty means absent" (not (npm-has? "" "0.1.0")))
    (t! "npm view: another version is not this one" (not (npm-has? "0.1.1" "0.1.0")))
    (t! "npm args: public access, a private userconfig, no provenance outside Actions"
        (= ["publish" "a.tgz" "--access" "public" "--userconfig=rc"] (npm-args "a.tgz" "0.1.0" false "rc")))
    (t! "npm packages: pdfium-wasm first, optional PP separate, all named by version" (= [["@3sln/pdfium-wasm" "dist/js/3sln-pdfium-wasm-0.1.0.tgz"] ["@3sln/emon" "dist/js/3sln-emon-0.1.0.tgz"] ["@3sln/emon-ppocr" "dist/js-ppocr/3sln-emon-ppocr-0.1.0.tgz"]] (npm-packages "0.1.0")))
    (t! "npm outcome: published when any package was, dry-run, else already-published"
        (and (= "published" (publish-outcome ["already-published" "published"])) (= "dry-run" (publish-outcome ["dry-run" "already-published"]))
             (= "already-published" (publish-outcome ["already-published" "already-published"]))))
    (t! "npm args: config cannot swallow provenance"
        (= ["publish" "a.tgz" "--access" "public" "--userconfig=rc" "--provenance"] (npm-args "a.tgz" "0.1.0" true "rc")))
    (t! "npm args: a prerelease goes to the next tag" (= ["--tag" "next"] (take-last 2 (npm-args "a.tgz" "0.2.0-rc.1" false "rc"))))
    (t! "central auth is bearer base64(user:pass)" (= "Bearer dTpw" (central-auth "u" "p")))
    (t! "central state: PUBLISHED" (= :published (:state (central-state "{\"deploymentState\":\"PUBLISHED\"}"))))
    (t! "central state: FAILED carries the errors" (let [s (central-state "{\"deploymentState\":\"FAILED\",\"errors\":{\"x\":[\"bad\"]}}")] (and (= :failed (:state s)) (:errors s))))
    (t! "central state: VALIDATING waits" (= :wait (:state (central-state "{\"deploymentState\":\"VALIDATING\"}"))))
    (t! "central state: garbage waits (never a false success)" (= :wait (:state (central-state "<html>"))))
    (t! "gpg key text: armored passes through" (str/starts-with? (gpg-key-text "-----BEGIN PGP PRIVATE KEY BLOCK-----\nabc\n-----END PGP PRIVATE KEY BLOCK-----") "-----BEGIN"))
    (t! "gpg key text: base64 is decoded"
        (str/starts-with? (gpg-key-text (.encodeToString (java.util.Base64/getEncoder) (.getBytes "-----BEGIN PGP PRIVATE KEY BLOCK-----\nabc" "UTF-8"))) "-----BEGIN"))
    (t! "fingerprint: the first secret key's"
        (= (apply str (repeat 40 "A"))
           (parse-fingerprint (str "sec:u:255:22:1111111111111111:1:::u:::scESC:::+:::23::0:\nfpr:::::::::" (apply str (repeat 40 "A")) ":\ngrp:::::::::GRIP:\nssb:u:255:18:2222222222222222:1:::::e:::+:::23:\nfpr:::::::::" (apply str (repeat 40 "B")) ":\n"))))
    (t! "digest-hex of a known file"
        (let [f (fs/create-temp-file)]
          (spit (str f) "abc")
          (let [ok (and (= "900150983cd24fb0d6963f7d28e17f72" (digest-hex "MD5" (io/file (str f))))
                        (= "a9993e364706816aba3e25717850c26c9cd0d89d" (digest-hex "SHA-1" (io/file (str f)))))]
            (fs/delete f) ok)))
    (t! "go tag" (= "go/v0.1.0" (go-tag "0.1.0")))
    (t! "go: no remote tag -> create" (= :create (go-decision {:head "h"})))
    (t! "go: remote tag on a child of HEAD -> exists" (= :exists (go-decision {:remote "r" :parent "h" :head "h" :valid-tree? true})))
    (t! "go: remote tag elsewhere -> conflict" (= :conflict (go-decision {:remote "r" :parent "x" :head "h"})))
    (t! "go: remote tag whose parent is unknown -> conflict" (= :conflict (go-decision {:remote "r" :parent nil :head "h"})))
    (t! "Go tree construction, legacy tags and checkout isolation"
        (let [dir (str (fs/create-temp-dir {:prefix "emon-go-test-"}))
              git! (fn [& args] (str/trim (:out (apply rl/run! {:dir dir} "git" args))))]
          (try
            (git! "init" "-q")
            (git! "config" "user.name" "Test") (git! "config" "user.email" "test@example.com")
            (fs/create-dirs (fs/path dir ".github/workflows"))
            (spit (str (fs/path dir ".github/workflows/old.yml")) "old")
            (spit (str (fs/path dir "keep")) "release")
            (git! "add" ".") (git! "commit" "-qm" "release")
            (let [head (git! "rev-parse" "HEAD")]
              (fs/delete (fs/path dir ".github/workflows/old.yml"))
              (spit (str (fs/path dir ".github/workflows/new.yml")) "new")
              (spit (str (fs/path dir "keep")) "main")
              (git! "add" ".") (git! "commit" "-qm" "default")
              (let [tip (git! "rev-parse" "HEAD") module (fs/path dir "module")]
                (fs/create-dirs module) (spit (str (fs/path module "go.mod")) "module example.com/go")
                (let [before (git! "status" "--porcelain")
                      commit (go-commit! dir head tip (str module) "0.1.0")
                      legacy (go-commit! dir head head (str module) "0.1.0")
                      paths (str/split-lines (git! "diff-tree" "--no-commit-id" "--name-only" "-r" head commit))]
                  (and (= head (git! "rev-parse" (str commit "^")))
                       (= (git! "rev-parse" (str tip ":.github/workflows")) (git! "rev-parse" (str commit ":.github/workflows")))
                       (= "release" (git! "show" (str commit ":keep")))
                       (= "module example.com/go" (git! "show" (str commit ":go/go.mod")))
                       (= tip (git! "rev-parse" "HEAD")) (= before (git! "status" "--porcelain"))
                       (go-shape? paths)
                       (go-shape? (str/split-lines (git! "diff-tree" "--no-commit-id" "--name-only" "-r" head legacy)))
                       (not (go-shape? ["go/go.mod" "keep"]))
                       (= :conflict (go-decision {:remote commit :parent head :head head :valid-tree? false}))))))
            (finally (fs/delete-tree dir)))))
    (t! "prerelease?" (and (prerelease? "1.0.0-rc.1") (not (prerelease? "1.0.0"))))
    ;; pub (K5)
    (t! "pub: the tag names the version, a pre-release included; nothing else is a tag of pub.yml"
        (and (= "0.3.0" (pub-tag->version "v0.3.0")) (= "0.3.0-preview.1" (pub-tag->version "v0.3.0-preview.1"))
             (nil? (pub-tag->version "emon-dart-v0.3.0")) (nil? (pub-tag->version "v0.3")) (nil? (pub-tag->version "emon-v0.3.0"))))
    (t! "pub: the url asks pub.dev about one version of one package" (= "https://pub.dev/api/packages/emon_core/versions/0.3.0-preview.1" (pub-version-url "emon_core" "0.3.0-preview.1")))
    (t! "pub: ten packages, once each, the two Flutter plugins marked"
        (and (= 10 (count pub-packages)) (= 10 (count (set (map :name pub-packages)))) (= #{"emon_ocr_mlkit" "emon_flutter"} (set (map :name (filter :flutter? pub-packages))))))
    (t! "pub: dependency order is checked" (and (= [] (pub-order-problems ["a" "b"] {"b" #{"a"}}))
                                                 (= ["a depends on b, which is published after it"] (pub-order-problems ["a" "b"] {"a" #{"b"}}))
                                                 (= ["a depends on c, which is not published"] (pub-order-problems ["a"] {"a" #{"c"}}))))
    (t! "pub: the order of pub-packages is a dependency order of the real pubspecs (dependencies only: not dev_dependencies, not hooks)"
        (let [dirs (for [{:keys [name]} pub-packages] [name (slurp (str "host/dart/" name "/pubspec.yaml"))])
              deps (into {} (for [[n text] dirs] [n (pub-deps text)]))]
          (and (= #{"emon_core"} (deps "emon_ocr_tesseract")) (contains? (deps "emon") "emon_ocr_winocr") (contains? (deps "emon_flutter") "emon_ocr_mlkit")
               (= [] (pub-order-problems (map :name pub-packages) deps)))))
    (t! "pub: every release Dart package is listed, including both marks packages"
        (= (set (map :name pub-packages))
           (set (for [d (fs/list-dir "host/dart")
                      :let [spec (str d "/pubspec.yaml")]
                      :when (and (fs/exists? spec)
                                 (or (#{"emon_marks" "emon_marks_financial"} (str (fs/file-name d)))
                                     (not (re-find #"(?m)^publish_to:\s*none\s*$" (slurp spec)))))]
                  (str (fs/file-name d))))))
    (t! "pub: the hash SHA256SUMS lists for the tree" (= "ab12" (sums-hash "ab12  emon-dart-1.tar.gz\ncd34  emon-c-1-x.tar.gz\n" "emon-dart-1.tar.gz")))
    (t! "pub: no hash for a name SHA256SUMS lacks" (nil? (sums-hash "ab12  emon-dart-1.tar.gz\n" "emon-dart-2.tar.gz")))
    (let [slept (atom []) polls (atom 0) logs (atom [])
          mk (fn [visible-after] (fn [url] (swap! polls inc)
                                   (if (>= @polls visible-after)
                                     {:status 200 :body (str "{\"versions\":[{\"version\":\"0.1.0\"},{\"version\":\"1.0.0-p.2\"}],\"url\":\"" url "\"}")}
                                     {:status 200 :body "{\"versions\":[{\"version\":\"0.1.0\"}]}"})))
          run (fn [fetch deps] (reset! slept []) (reset! polls 0) (reset! logs [])
                (pub-wait-deps {:deps deps :v "1.0.0-p.2" :fetch fetch :sleep! #(swap! slept conj %) :say! #(swap! logs conj %)}))]
      (t! "pub: the dependency wait is immediate when the versions are there" (and (= [] (run (mk 1) #{"emon_core"})) (= [] @slept)))
      (t! "pub: no dependencies, nothing to wait for" (and (= [] (run (mk 99) #{})) (= [] @slept) (zero? @polls)))
      (t! "pub: the wait polls every 30s until the version shows" (and (= [] (run (mk 3) #{"emon_core"})) (= [30000 30000] @slept) (= 2 (count @logs))))
      (t! "pub: the wait gives up after 15 minutes naming the missing package"
          (and (= ["emon_core"] (run (mk 9999) #{"emon_core"})) (= 30 (count @slept)) (= 900000 (reduce + @slept))))
      (t! "pub: a 404 or an unreachable pub.dev counts as missing"
          (and (= ["a"] (pub-wait-deps {:deps #{"a"} :v "1" :fetch (constantly {:status 404 :body ""}) :sleep! identity :say! identity :polls 2}))
               (= ["a"] (pub-wait-deps {:deps #{"a"} :v "1" :fetch (constantly {:status nil :body "boom"}) :sleep! identity :say! identity :polls 1}))))
    (let [slept (atom []) tries (atom 0)
          go (fn [ok-at polls] (reset! slept []) (reset! tries 0)
               (pub-wait-resolves {:what "x 1" :resolves? #(>= (swap! tries inc) ok-at) :sleep! #(swap! slept conj %) :say! identity :polls polls}))]
      (t! "pub: the resolver wait is immediate when the dependencies resolve" (and (true? (go 1 30)) (= [] @slept)))
      (t! "pub: the resolver wait retries every 30s until they resolve" (and (true? (go 3 30)) (= [30000 30000] @slept)))
      (t! "pub: the resolver wait gives up after 15 minutes" (and (false? (go 9999 30)) (= 900000 (reduce + @slept))))))
    (done!)))

;; ---------------------------------------------------------------------------------------------------- main
(defn -main [args]
  (let [dry? (boolean (some #{"--dry-run"} args))
        opt (fn [f] (second (drop-while #(not= f %) args)))
        [registry & more] (remove #{"--dry-run"} args)
        usage "usage: bb publish crates|npm|nuget|maven|go [--dry-run] | pub --tag vX.Y.Z --dir DIR [--dry-run] | --self-test"]
    (when (and (seq more) (not= registry "pub")) (rl/die 2 usage))
    (say "bb publish " registry (when dry? " (dry run)") " " (version))
    (case registry
      "crates" (crates dry?) "npm" (npm dry?) "nuget" (nuget dry?) "maven" (maven dry?) "go" (go dry?)
      "pub" (pub dry? {:tag (opt "--tag") :dir (opt "--dir")})
      (rl/die 2 usage))))

(when (= *file* (System/getProperty "babashka.file"))
  (if (= ["--self-test"] (vec *command-line-args*))
    (self-test)
    (-main *command-line-args*)))
