#!/usr/bin/env bb
;; THE PROJECT WEBSITE: the deck in deck/ (@3sln/deck: Markdown cards and live <deck-demo>s), built into a static site.   tools/deck/build.clj   (bb deck)
;;
;;     bb deck [--out DIR] [--wasm FILE] [--no-runtime] [--check] [--smoke] [--serve [PORT]]
;;     bb deck --self-test
;;
;;   (default)     npm ci --prefix deck when its lockfile changed; `bb demo --out deck/runtime` (emon.wasm, the SDK, pdfium, Tesseract, the samples, the
;;                 financial model); deck-build of a copy whose cards carry version.edn's version (they hold 0.0.0-dev), into deck/out; the redirects of the old site's URLs (stub pages and a 404 handler); --out DIR copies deck/out there
;;   --wasm FILE   passed to `bb demo`: use this emon.wasm instead of building it
;;   --no-runtime  do not stage the runtime (the cards, the deck data and the redirects only; the demos need it, the static check does not)
;;   --check       the static check, no browser: every card has a unique slug, every `?c=` link and every redirect names a card, every <deck-demo src> exists,
;;                 every financial sample's PDF is there, no stray .md/.html outside cards/ turns into a card, the manifest lists every card. The fast core runs
;;                 `bb deck --no-runtime --check`.
;;   --smoke       serve the built site and drive it in headless Chrome (CDP, no Node): the converter converts a born-digital sample, the financial-marks demo
;;                 marks a document and its crawl scores at least SMOKE-MIN fields, the gallery opens a sample, the old /demo/ and /docs/cli/ URLs land on their
;;                 cards, and no page logs an error. NOT a gate (it needs Chrome and the runtime).
;;   --serve       serve the built site at http://127.0.0.1:8080/ (or PORT), as GitHub Pages would
;;   --self-test   plant each static failure in a copy of the cards and check it is caught
(require '[babashka.fs :as fs]
         '[babashka.process :refer [process]]
         '[babashka.http-client :as http]
         '[babashka.http-client.websocket :as ws]
         '[cheshire.core :as json]
         '[clojure.string :as str]
         '[org.httpkit.server :as server])

(def args (vec *command-line-args*))
(defn has? [x] (boolean (some #{x} args)))
(defn opt [k] (let [i (.indexOf ^java.util.List args k)] (when (and (>= i 0) (< (inc i) (count args)) (not (str/starts-with? (nth args (inc i)) "--"))) (nth args (inc i)))))
(defn die [& m] (println "FAIL" (apply str m)) (System/exit 1))
(defn run! [opts & cmd] (let [r @(apply process (merge {:inherit true} opts) cmd)] (when-not (zero? (:exit r)) (die (str/join " " cmd) " exited " (:exit r)))))
(def deck "deck")
(def built (str deck "/out"))
(def SMOKE-MIN 40) ; fields of 56 the crawl must score with the default tags (46 when this was written)

;; ------------------------------------------------------------------------------------------------------------------ the old site's URLs
;; Every page the old site (site/, tools/site) published, in every language, lands on the card that replaced it.
(def languages ["es" "pt-br" "fr" "de" "ja" "zh-hans" "ko"])
(def doc-pages {"docs" "introduction" "docs/cli" "cli" "docs/model" "model" "docs/options" "options" "docs/hosts" "hosts"
                "docs/hosts/rust" "hosts/rust" "docs/hosts/go" "hosts/go" "docs/hosts/java" "hosts/java" "docs/hosts/csharp" "hosts/csharp"
                "docs/hosts/js" "hosts/js" "docs/hosts/c" "hosts/c" "docs/hosts/pod" "hosts/pod" "docs/contributing" "contributing" "docs/releasing" "releasing"})
(defn redirects [samples]
  (let [pages (merge doc-pages {"demo" "demos/convert" "samples" "demos/samples" "install" "getting-started"}
                     (into {} (for [id samples] [(str "samples/" id) (str "demos/samples&sample=" id)])))]
    (merge pages
           (into {} (for [l languages] [l (str "i18n/" l)]))
           (into {} (for [l languages [p c] (select-keys pages (concat ["demo" "samples" "install"] (map #(str "samples/" %) samples)))] [(str l "/" p) c])))))
(defn sample-ids [] (map :id (clojure.edn/read-string (slurp "samples/catalog.edn"))))

(defn stub [target]
  (let [url (str "/?c=" target)]
    (str "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Moved</title><meta name=\"robots\" content=\"noindex\">"
         "<link rel=\"canonical\" href=\"https://emon.3sln.com" url "\"><meta http-equiv=\"refresh\" content=\"0; url=" url "\"></head>"
         "<body><p>This page moved to <a href=\"" url "\">" url "</a>.</p></body></html>\n")))

(defn not-found [rs]
  ;; GitHub Pages serves 404.html for any path it has no file for: the old pages' sub-paths, and the old sample files (/samples/x.pdf -> /runtime/samples/x.pdf)
  (str "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Not found</title><meta name=\"robots\" content=\"noindex\"><script>\n"
       "const pages = " (json/generate-string rs) ";\n"
       "const p = location.pathname.replace(/^\\/+|\\/+$/g, '').replace(/\\/index\\.html$/, '');\n"
       "const file = p.match(/^(?:[a-z-]+\\/)?samples\\/([^/]+\\.[a-z0-9]+)$/i);\n"
       "if (file) location.replace('/runtime/samples/' + file[1]);\n"
       "else { let q = p; while (q && !(q in pages)) q = q.replace(/\\/?[^/]*$/, ''); if (q) location.replace('/?c=' + pages[q]); }\n"
       "</script></head><body><p>Not found. The <a href=\"/\">emon documentation and demos</a> start here.</p></body></html>\n"))

(defn write-redirects! [out]
  (let [rs (redirects (sample-ids))]
    (doseq [[p target] rs] (fs/create-dirs (str out "/" p)) (spit (str out "/" p "/index.html") (stub target)))
    (spit (str out "/404.html") (not-found rs))
    (spit (str out "/.nojekyll") "")
    (println (str "  ok   " (count rs) " redirects of the old site's pages and a 404 handler"))))

;; ------------------------------------------------------------------------------------------------------------------ the static check
(defn front-matter [s] (second (re-find #"(?s)\A---\n(.*?)\n---\n" s)))
(defn check-static
  "Problems found in a deck root and its build (a seq of strings, empty when sound)."
  [root out]
  (let [problems (atom [])
        fail! (fn [& m] (swap! problems conj (apply str m)))
        cards (sort (map str (fs/glob (str root "/cards") "**.md")))
        rel #(str (fs/relativize root %))
        slugs (frequencies (for [c cards] (or (some->> (front-matter (slurp c)) (re-find #"(?m)^slug:\s*(\S+)") second) (do (fail! (rel c) ": no slug in its front matter") nil))))
        known (set (keys slugs))]
    (doseq [[s n] slugs :when (and s (> n 1))] (fail! "slug " s " is used by " n " cards"))
    (doseq [c cards :let [t (slurp c)]]
      (when-not (re-find #"(?m)^# " t) (fail! (rel c) ": no title heading"))
      (doseq [[_ target] (re-seq #"\(\?c=([^)&#\s]+)" t) :when (not (known target))] (fail! (rel c) ": links ?c=" target ", which is no card"))
      (doseq [[_ src] (re-seq #"<deck-demo[^>]*\ssrc=\"([^\"]+)\"" t) :when (not (fs/exists? (str root src)))] (fail! (rel c) ": <deck-demo src=\"" src "\"> does not exist")))
    (doseq [f (fs/glob root "**.{md,html}") :let [r (rel f)]
            :when (not (re-find #"^(cards/|node_modules/|out/|runtime/)" r))]
      (fail! r ": an .md or .html file outside cards/ would become a card"))
    (doseq [[p target] (redirects (sample-ids)) :let [slug (first (str/split target #"&"))] :when (not (known slug))] (fail! "the redirect of /" p "/ names " slug ", which is no card"))
    (let [cat (str root "/samples/financial/catalog.json")]
      (if-not (fs/exists? cat) (fail! "samples/financial/catalog.json is missing (bb deck-samples)")
        (doseq [{:keys [file]} (json/parse-string (slurp cat) true) :when (not (fs/exists? (str root "/samples/financial/" file)))] (fail! "samples/financial/" file " is in the catalogue and missing"))))
    (when out
      (let [m (str out "/deck-manifest.json")]
        (if-not (fs/exists? m) (fail! m " is missing: the deck did not build")
          (let [listed (set (map :slug (:cards (json/parse-string (slurp m) true))))]
            (doseq [s (sort known) :when (not (listed s))] (fail! "card " s " is not in " m)))))
      (doseq [f (fs/glob (str out "/cards") "**.md") :when (str/includes? (slurp (str f)) "0.0.0-dev")] (fail! f " still holds the version placeholder: the build did not stamp it"))
      (doseq [p ["404.html" "demo/index.html" "docs/cli/index.html"] :when (not (fs/exists? (str out "/" p)))] (fail! out "/" p " is missing")))
    @problems))

(defn report! [problems what]
  (if (seq problems)
    (do (doseq [p problems] (println "  FAIL" p)) (die (count problems) " problem(s) in " what))
    (println "  ok  " what)))

;; ------------------------------------------------------------------------------------------------------------------ serve
(def mime {"html" "text/html; charset=utf-8" "js" "text/javascript; charset=utf-8" "mjs" "text/javascript; charset=utf-8" "json" "application/json; charset=utf-8"
           "css" "text/css; charset=utf-8" "md" "text/markdown; charset=utf-8" "txt" "text/plain; charset=utf-8" "svg" "image/svg+xml" "png" "image/png" "jpg" "image/jpeg"
           "wasm" "application/wasm" "pdf" "application/pdf" "gz" "application/gzip" "xml" "application/xml"})
(defn serve [dir port]
  (let [root (fs/absolutize dir)
        file-response (fn [f status] {:status status :headers {"Content-Type" (get mime (fs/extension f) "application/octet-stream") "Cache-Control" "no-store"} :body (fs/file f)})]
    (server/run-server
     (fn [{:keys [uri]}]
       (let [p (java.net.URLDecoder/decode ^String uri "UTF-8")
             f (fs/path root (subs p 1))
             f (if (fs/directory? f) (fs/path f "index.html") f)]
         (cond (not (str/starts-with? (str (fs/normalize f)) (str root))) {:status 403 :body "Forbidden"}
               (fs/regular-file? f) (file-response f 200)
               (fs/exists? (fs/path root "404.html")) (file-response (fs/path root "404.html") 404)
               :else {:status 404 :body "Not found"})))
     {:port port :ip "127.0.0.1"})))

;; ------------------------------------------------------------------------------------------------------------------ headless Chrome over CDP
(defn find-chrome []
  (or (first (filter #(and % (fs/exists? %)) [(System/getenv "EMON_CHROME") (System/getenv "CHROME") "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
                                               "/Applications/Chromium.app/Contents/MacOS/Chromium" "/usr/bin/google-chrome" "/usr/bin/google-chrome-stable" "/usr/bin/chromium" "/usr/bin/chromium-browser"]))
      (die "Chrome or Chromium is needed for --smoke (EMON_CHROME)")))

(defn cdp-open []
  (let [profile (str (fs/create-temp-dir {:prefix "emon-deck-chrome"}))
        proc (process {:out :string :err :string} (find-chrome) "--headless=new" "--disable-gpu" "--no-first-run" "--no-default-browser-check" "--window-size=1500,1100"
                      "--remote-debugging-port=0" (str "--user-data-dir=" profile) "about:blank")
        portfile (fs/file profile "DevToolsActivePort")
        _ (loop [i 0] (when-not (fs/exists? portfile) (when (> i 200) (die "Chrome did not start")) (Thread/sleep 100) (recur (inc i))))
        port (first (str/split-lines (slurp portfile)))
        target (json/parse-string (:body (http/put (str "http://127.0.0.1:" port "/json/new?about:blank"))) true)
        pending (atom {}) next-id (atom 0) errors (atom []) buf (StringBuilder.)
        on-msg (fn [m]
                 (if-let [p (and (:id m) (get @pending (:id m)))]
                   (do (swap! pending dissoc (:id m)) (deliver p m))
                   (case (:method m)
                     "Runtime.exceptionThrown" (swap! errors conj (str "exception: " (get-in m [:params :exceptionDetails :exception :description] (get-in m [:params :exceptionDetails :text]))))
                     "Runtime.consoleAPICalled" (when (= "error" (get-in m [:params :type])) (swap! errors conj (str "console.error: " (str/join " " (map #(or (:value %) (:description %)) (get-in m [:params :args]))))))
                     "Log.entryAdded" (when (= "error" (get-in m [:params :entry :level])) (swap! errors conj (str "log: " (get-in m [:params :entry :text]) " " (get-in m [:params :entry :url]))))
                     nil)))
        sock (ws/websocket {:uri (:webSocketDebuggerUrl target)
                            :on-message (fn [_ data last?] (.append buf (str data)) (when last? (let [s (str buf)] (.setLength buf 0) (on-msg (json/parse-string s true)))))})
        send (fn [method params]
               (let [id (swap! next-id inc) p (promise)]
                 (swap! pending assoc id p)
                 (ws/send! sock (json/generate-string {:id id :method method :params params}))
                 (let [r (deref p 120000 ::timeout)]
                   (cond (= r ::timeout) (die "CDP " method " timed out")
                         (:error r) (die "CDP " method ": " (:message (:error r)))
                         :else (:result r)))))]
    (send "Runtime.enable" {}) (send "Log.enable" {}) (send "Page.enable" {})
    {:send send :errors errors
     :close (fn [] (try (ws/close! sock) (catch Exception _))
              (let [^Process p (:proc proc)] (.destroy p) (.waitFor p 10 java.util.concurrent.TimeUnit/SECONDS))
              (try (fs/delete-tree profile) (catch Exception _ (println "  note: could not remove the Chrome profile" profile))))}))

(defn js [{:keys [send]} expr]
  (let [r (send "Runtime.evaluate" {:expression expr :awaitPromise true :returnByValue true})]
    (when-let [e (:exceptionDetails r)] (die "page script failed: " (get-in e [:exception :description] (:text e))))
    (get-in r [:result :value])))
(defn goto! [b url] ((:send b) "Page.navigate" {:url url}) (Thread/sleep 300)
  (loop [i 0] (when-not (= "complete" (js b "document.readyState")) (when (> i 300) (die url " did not load")) (Thread/sleep 100) (recur (inc i)))))
;; the demos render into nested shadow roots: deep text and deep clicks
(def deep "(sel) => { const out = []; const walk = (r) => { r.querySelectorAll(sel).forEach((e) => out.push(e)); r.querySelectorAll('*').forEach((e) => e.shadowRoot && walk(e.shadowRoot)); }; walk(document); return out; }")
(defn text [b] (js b (str "(" deep ")('.wrap').map((e) => e.innerText).join('\\n')")))
(def in-demos "(sel) => { const out = []; const walk = (r) => { r.querySelectorAll(sel).forEach((e) => out.push(e)); r.querySelectorAll('*').forEach((e) => e.shadowRoot && walk(e.shadowRoot)); }; document.querySelectorAll('deck-demo').forEach((d) => d.shadowRoot && walk(d.shadowRoot)); return out; }")
(defn click! [b label] (js b (str "(" in-demos ")('*').filter((e) => e.textContent.trim() === " (json/generate-string label) " && (e.tagName === 'BUTTON' || e.children.length === 0)).slice(0, 1).map((e) => (e.click(), 1)).length")))
(defn wait-text [b re what ms]
  (let [t0 (System/currentTimeMillis)]
    (loop []
      (let [t (text b)]
        (cond (re-find re t) t
              (> (- (System/currentTimeMillis) t0) ms) (die what ": timed out; the demo shows:\n" (subs t 0 (min 300 (count t))))
              :else (do (Thread/sleep 500) (recur)))))))

(defn smoke [dir]
  (let [port 8765 stop (serve dir port) base (str "http://127.0.0.1:" port "/") b (cdp-open)]
    (try
      (goto! b (str base "?c=introduction"))
      (wait-text b #"" "introduction" 5000)
      (goto! b (str base "?c=demos/convert"))
      (wait-text b #"Pick a file" "the converter starts" 30000)
      (click! b "Invoice")
      (println "  ok  " (re-find #"[^\n]*done in[^\n]*" (wait-text b #"done in" "the converter converts invoice.pdf" 90000)))
      (goto! b (str base "?c=demos/financial-marks"))
      (wait-text b #"converted and marked" "the financial demo marks its first document" 90000)
      (click! b "Crawl") (Thread/sleep 800) (click! b "Crawl every sample")
      (let [t (wait-text b #"on 15 of 15 documents" "the financial crawl" 240000)
            [_ hit total] (re-find #"(\d+) / (\d+) fields" t)]
        (when (< (parse-long hit) SMOKE-MIN) (die "the crawl scores " hit "/" total " fields, under " SMOKE-MIN))
        (println (str "  ok   the financial crawl scores " hit "/" total " fields (at least " SMOKE-MIN ")")))
      (goto! b (str base "?c=demos/samples&sample=cjk"))
      (wait-text b #"CJK|Chinese|Japanese" "the gallery opens the cjk sample" 30000)
      (println "  ok   the gallery opens ?sample=cjk")
      (doseq [[old want] [["demo/" "c=demos/convert"] ["docs/cli/" "c=cli"] ["ja/" "c=i18n/ja"] ["docs/hosts/go/extra" "c=hosts/go"]]]
        (goto! b (str base old)) (Thread/sleep 1200)
        (let [href (js b "location.href")] (when-not (str/includes? href want) (die "/" old " landed on " href ", not ?" want))))
      (println "  ok   the old /demo/, /docs/cli/, /ja/ and a deeper /docs/ path land on their cards")
      (let [errs (remove #(re-find #"favicon|404 \(Not Found\).*docs/hosts/go/extra" %) @(:errors b))]
        (when (seq errs) (die "the pages logged errors:\n  " (str/join "\n  " errs))))
      (println "  ok   no page logged an error")
      (finally ((:close b)) (stop)))))

;; ------------------------------------------------------------------------------------------------------------------ self-test
(defn self-test []
  (let [tmp (str (fs/create-temp-dir {:prefix "emon-deck-selftest"}))
        fresh! (fn [] (fs/delete-tree tmp) (fs/create-dirs tmp)
                 (doseq [d ["cards" "demos" "samples"]] (fs/copy-tree (str deck "/" d) (str tmp "/" d))))
        case! (fn [what re plant]
                (fresh!) (plant)
                (let [ps (check-static tmp nil)]
                  (if (some #(re-find re %) ps) (println "  ok   caught:" what) (die "self-test: " what " was not caught; problems: " (pr-str ps)))))]
    (fresh!)
    (let [ps (check-static tmp nil)] (when (seq ps) (die "self-test: the clean copy has problems: " (pr-str ps))))
    (case! "a link to no card" #"links \?c=nowhere" #(spit (str tmp "/cards/cli.md") "\nSee [x](?c=nowhere).\n" :append true))
    (case! "a demo module that does not exist" #"deck-demo src=\"/demos/missing.js\"" #(spit (str tmp "/cards/cli.md") "\n<deck-demo id=\"m\" src=\"/demos/missing.js\"></deck-demo>\n" :append true))
    (case! "a duplicate slug" #"slug cli is used by 2" #(fs/copy (str tmp "/cards/cli.md") (str tmp "/cards/cli-copy.md")))
    (case! "a card without a slug" #"no slug" #(spit (str tmp "/cards/stray.md") "---\ntitle: Stray\n---\n\n# Stray\n"))
    (case! "a stray HTML file that would become a card" #"samples/financial/x.html: an .md or .html" #(spit (str tmp "/samples/financial/x.html") "<p>x</p>"))
    (case! "a redirect to a removed card" #"redirect of /docs/cli/ names cli" #(fs/delete (str tmp "/cards/cli.md")))
    (case! "a financial sample missing" #"en-receipt.pdf is in the catalogue and missing" #(fs/delete (str tmp "/samples/financial/en-receipt.pdf")))
    (fs/delete-tree tmp)
    (println "  ok   deck self-test: every planted failure is caught")))

;; ------------------------------------------------------------------------------------------------------------------ the stamped build
;; The cards' install lines hold the version placeholder (D886: tracked release fields are 0.0.0-dev; `bb version --check` holds them). deck-build runs on
;; a copy, .deck-stage/ beside deck/ (the same depth, so the demos' relative imports of release/pkg still resolve), whose cards carry version.edn's version;
;; its node_modules and runtime are links to deck's. The output moves to deck/out. `deck-dev` in deck/ shows the placeholder.
(def stage ".deck-stage")
(defn build-stamped! []
  (let [version (:version (clojure.edn/read-string (slurp "version.edn")))]
    (fs/delete-tree stage)
    (fs/create-dirs stage)
    (doseq [f (fs/list-dir deck) :let [n (str (fs/file-name f))] :when (not (#{"node_modules" "out" "runtime"} n))]
      (if (fs/directory? f) (fs/copy-tree f (str stage "/" n)) (fs/copy f (str stage "/" n))))
    (doseq [n ["node_modules" "runtime"] :when (fs/exists? (str deck "/" n))]
      (fs/create-sym-link (str stage "/" n) (fs/absolutize (str deck "/" n))))
    (doseq [f (fs/glob (str stage "/cards") "**.md")]
      (spit (str f) (str/replace (slurp (str f)) "0.0.0-dev" version)))
    (run! {:dir stage} "node_modules/.bin/deck-build")
    (fs/delete-tree built)
    (fs/move (str stage "/out") built)
    (fs/delete-tree stage)
    (println (str "  ok   built " built " with the cards stamped " version))))

;; ------------------------------------------------------------------------------------------------------------------ main
(defn deps-current? []
  (try (let [lock (json/parse-string (slurp (str deck "/package-lock.json"))) installed (json/parse-string (slurp (str deck "/node_modules/.package-lock.json")))]
         (every? (fn [[k v]] (or (= k "") (= (get v "version") (get-in installed ["packages" k "version"])))) (get lock "packages")))
       (catch Exception _ false)))

(cond
  (has? "--self-test") (self-test)
  :else
  (do
    (when-not (deps-current?) (run! {} "npm" "ci" "--prefix" deck "--no-audit" "--no-fund"))
    (if (has? "--no-runtime")
      (println "SKIP runtime -- --no-runtime (the demos need `bb demo --out deck/runtime`)")
      (apply run! {} "bb" "tools/demo/build.clj" "--out" (str deck "/runtime") (when-let [w (opt "--wasm")] ["--wasm" w])))
    (build-stamped!)
    (write-redirects! built)
    (when (has? "--check") (report! (check-static deck built) "the deck's cards, links, demos, samples and redirects"))
    (when (has? "--smoke")
      (when-not (fs/exists? (str built "/runtime/emon.wasm")) (die "--smoke needs the runtime (drop --no-runtime)"))
      (smoke built))
    (when-let [o (opt "--out")]
      (fs/delete-tree o) (fs/copy-tree built o) (println "  ok   copied to" o))
    (when (has? "--serve")
      (let [port (parse-long (or (opt "--serve") "8080"))]
        (serve built port)
        (println (str "  http://127.0.0.1:" port "/"))
        @(promise)))))
