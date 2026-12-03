#!/usr/bin/env bb
;; The multi-image receipt samples (samples/receipts-*.jpg, D944), cut from real photographed till receipts of the ExpressExpense SRD
;; (MIT; see test/corpus/DATASETS.md). Needs ImageMagick (`magick`). NOT a gate.
;;
;;     bb tools/synth/receipt_photos.clj SRD_DIR OUT_DIR
;;
;; receipts-long-1..3.jpg   the one long receipt 1151-receipt.jpg (EXIF-rotated upright, scaled to 1200 px wide, the server's name covered)
;;                          cut into three overlapping slices (3-4 text lines shared by neighbours), each with its own small rotation,
;;                          brightness and contrast, so they look like three separate phone photos taken down the paper.
;; receipts-batch-1..3.jpg  three different receipts (1140, 1184, 1187) at their own size, the server/host name covered with a plain box.
(require '[babashka.process :refer [shell]] '[babashka.fs :as fs])

(defn magick [& args] (apply shell "magick" args))

(defn -main [[srd out]]
  (when-not (and srd out) (println "usage: receipt_photos.clj SRD_DIR OUT_DIR") (System/exit 2))
  (fs/create-dirs out)
  (let [long-src (str srd "/1151-receipt.jpg")
        base (str out "/.long-base.png")]
    ;; 1200x1600; cover "Cheryl V" (server) at x 480-645, y 352-392
    (magick long-src "-auto-orient" "-resize" "1200x" "-fill" "#d9d9d6" "-draw" "rectangle 478,350 650,394" base)
    ;; [y0 y1 rotate-degrees brightness% contrast%]
    (doseq [[i [y0 y1 rot br co]] (map-indexed vector [[0 780 -1.2 100 0] [600 1285 0.9 94 8] [1075 1600 -0.6 104 -5]])]
      (magick base "-crop" (format "1200x%d+0+%d" (- y1 y0) y0) "+repage"
              "-background" "#4a3220" "-rotate" (str rot)
              "-brightness-contrast" (format "%d,%d" (- br 100) co)
              "-quality" "80" (format "%s/receipts-long-%d.jpg" out (inc i))))
    (fs/delete base))
  ;; [file box-in-696/845/750-wide-preview-coordinates scale fill]
  (doseq [[i [n [x y w h] sc fill]] (map-indexed vector [["1140" [138 118 86 28] 1.506 "#e6e3de"]
                                                         ["1184" [8 90 192 36] 1.389 "#eef2f6"]
                                                         ["1187" [472 188 98 28] 1.365 "#f2f2f2"]])]
    (let [r (fn [v] (long (* v sc)))]
      (magick (str srd "/" n "-receipt.jpg") "-fill" fill "-draw"
              (format "rectangle %d,%d %d,%d" (r x) (r y) (r (+ x w)) (r (+ y h)))
              "-quality" "82" (format "%s/receipts-batch-%d.jpg" out (inc i))))))

(-main *command-line-args*)
