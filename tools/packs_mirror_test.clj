;; The s3 upload path of tools/packs_mirror.clj against a fake S3 endpoint (P13.17, D936).   bb packs mirror-test
;; The fake server recomputes every request's SigV4 signature from the headers it received (so a wrong key, region, date scope or unsigned header fails),
;; keeps objects in memory, and answers HEAD 404 until the key was put. Not a gate (no network, but it binds a local port). No real credentials are used.
(require '[babashka.fs :as fs] '[clojure.string :as str])
(load-file "tools/packs_mirror.clj")
(require '[corpus :as corpus])
(require '[org.httpkit.server :as hk])

(def ak "AKIDTESTONLY") (def sk "test-secret-not-real") (def region "auto")
(def store (atom {})) (def log (atom [])) (def bad-sigs (atom 0))

(defn handler [{:keys [headers request-method uri body]}]
  (let [h (into {} (for [[k v] headers] [(str/lower-case k) v]))
        method (str/upper-case (name request-method)) path uri
        body (if body (.readAllBytes ^java.io.InputStream body) (byte-array 0))
        auth (get h "authorization")
        signed (set (str/split (second (re-find #"SignedHeaders=([^,]+)" (str auth))) #";"))
        hdrs (into {} (for [n signed] [n (get h n)]))
        want (corpus/authorization {:method method :path path :query [] :headers hdrs :payload-hash (get h "x-amz-content-sha256")
                                    :region region :service "s3" :access-key ak :secret-key sk :amz-date (get h "x-amz-date")})
        status (cond (not= want auth) (do (swap! bad-sigs inc) 403)
                     (and (= method "PUT") (not= (get h "x-amz-content-sha256") (corpus/sha256-hex body))) 400
                     (= method "HEAD") (if (@store path) 200 404)
                     (= method "PUT") (if (and (@store path) (= "*" (get h "if-none-match"))) 412 (do (swap! store assoc path {:body body :h h}) 200))
                     :else 405)]
    (swap! log conj [method path status])
    {:status status}))

(def server (hk/run-server handler {:ip "127.0.0.1" :port 0}))
(def endpoint (str "http://127.0.0.1:" (:local-port (meta server))))
(def env {"EMON_S3_ENDPOINT" endpoint "EMON_S3_REGION" region "EMON_S3_ACCESS_KEY_ID" ak "EMON_S3_SECRET_ACCESS_KEY" sk "EMON_S3_PATH_STYLE" "true"
          "EMON_CORPUS_BUCKET" "corpus-bucket-must-not-be-used"})

(def fails (atom []))
(defn check [what ok] (println (if ok "  ok  " "  FAIL") what) (when-not ok (swap! fails conj what)))

(try
  (let [{:keys [cfg]} (s3-config env)
        tmp (str (fs/create-temp-dir))
        a (.getBytes "pack bytes A") b (.getBytes "pack bytes B")
        sha #(corpus/sha256-hex %)
        mk (fn [bs nm] (let [p (str tmp "/" (sha bs))] (spit p (String. bs)) {:f {:sha256 (sha bs) :bytes (alength bs) :name nm} :p p}))
        fa (mk a "a.traineddata") fb (mk b "b.zip")
        files [(:f fa) (:f fb)]
        paths {(:sha256 (:f fa)) (:p fa) (:sha256 (:f fb)) (:p fb)}
        ops {:has? #(s3-has? cfg %) :put! #(put-s3! cfg %1 %2) :fetch #(paths (:sha256 %))}]
    (check "the bucket is emon-packs, not EMON_CORPUS_BUCKET" (= "emon-packs" (:bucket cfg)))
    (check "EMON_PACKS_BUCKET overrides it" (= "x" (:bucket (:cfg (s3-config (assoc env "EMON_PACKS_BUCKET" "x"))))))
    (check "missing settings are named, values never" (= ["EMON_S3_REGION"] (:missing (s3-config (dissoc env "EMON_S3_REGION")))))
    (let [r (upload-files files (assoc ops :dry-run true))]
      (check "dry run lists both and puts nothing" (and (= 2 (count (:put r))) (empty? @store))))
    (let [r (upload-files [(:f fa)] ops)]
      (check "a new key is put, signed correctly" (and (= [(:sha256 (:f fa))] (:put r)) (zero? @bad-sigs) (= 1 (count @store)))))
    (let [obj (@store (str "/emon-packs/sha256/" (:sha256 (:f fa))))]
      (check "stored at /emon-packs/sha256/<hex> with the right bytes" (and obj (= (:sha256 (:f fa)) (sha (:body obj)))))
      (check "immutable Cache-Control and content type sent" (and (= cache-control (get-in obj [:h "cache-control"])) (= "application/octet-stream" (get-in obj [:h "content-type"])))))
    (let [r (upload-files files ops)]
      (check "a second run skips the existing key and puts only the new one" (and (= [(:sha256 (:f fa))] (:skipped r)) (= [(:sha256 (:f fb))] (:put r)) (= 2 (count @store)))))
    (let [n (count (filter #(= "PUT" (first %)) @log)) r (upload-files files ops)]
      (check "a full re-run puts nothing" (and (empty? (:put r)) (= n (count (filter #(= "PUT" (first %)) @log))))))
    (check "no request failed its signature check" (zero? @bad-sigs))
    (let [bad-cfg (assoc cfg :secret-key "wrong")]
      (check "a wrong secret is refused by the endpoint" (= 403 (:status (corpus/s3-request bad-cfg :head "sha256/x" {})))))
    (check "the pre-put check refuses bytes that do not match the pin (upload-files exits on it)"
           (and (not (ok-file? (:p fb) (sha (.getBytes "other")) (:bytes (:f fb)))) (not (ok-file? (:p fb) (:sha256 (:f fb)) 1)) (ok-file? (:p fb) (:sha256 (:f fb)) (:bytes (:f fb))))))
  (finally (server)))
(if (seq @fails) (do (println "  FAIL mirror-test:" (count @fails)) (System/exit 1)) (println "  ok   mirror-test: the s3 path signs, skips, and refuses as specified"))
