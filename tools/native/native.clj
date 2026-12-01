#!/usr/bin/env bb
;; Static Tesseract and Leptonica with their codecs, built from pinned tarballs.   bb native   (DEVLOG P11.5, D540; D524, D526)
;;
;;   bb native [--triple T] [--jobs N] [--force]   fetch (sha256-checked), extract and build the host's triple into .cache/native/<triple>/
;;   bb native --audit [--triple T]                 inspect the result: static libraries only, no unlisted library, no jbig2dec, JBIG-KIT, OpenJPEG
;;                                                  or other excluded symbol (nm), no excluded name in a .pc file, a CMake cache or a link line
;;   bb native --licenses [--check]                 write (or verify) the licence texts of tools/native/native.edn into release/licenses/, from the
;;                                                  source tarballs and the pinned pdfium-binaries archive (nothing else is downloaded)
;;   bb native --check                              native.edn is well formed, every triple is in native.yml and has a pdfium pin
;;   bb native --audit [--triple T] [--lib-dir D]   (mobile triples, K6/D897: also the shipped library of `bb mobile`, .cache/mobile/<triple>/: Android .so 16 KB
;;                                                  aligned, soname, only libc/libm/libdl needed, exports = emon.h; iOS dylib: platform, minos, install name, deps)
;;   bb native --audit [--lib-dir D]             on macOS/Linux also audit exports of a staged C bundle, or the unpacked bundle at D
;;   bb native --self-test                          plants each violation in a temporary prefix and requires the audit to name it
;;   bb native --fetch                              only download and verify the sources
;;
;; NOT a gate (it downloads and compiles for minutes); `bb release-audit` and `bb ci coverage` are the gates that hold its inputs.
;; Native builds work on the HOST only; the other triples are built by .github/workflows/native.yml on their own runners. The MOBILE triples (K6, D897) are the
;; exception: they are cross-compiled with the Android NDK (`ANDROID_NDK_HOME`, r28 or newer; from macOS or Linux) or Xcode's iPhoneOS and iPhoneSimulator SDKs (macOS),
;; so `bb native --triple aarch64-linux-android` runs on any machine that has the NDK. `bb mobile` (tools/native/mobile.clj) builds libemon over the prefix.
;;
;;   .cache/native/dl/              the verified tarballs            .cache/native/src/<name>-<ver>/   the extracted sources
;;   .cache/native/build/<triple>/  one CMake build tree and one log per component
;;   .cache/native/<triple>/        the install prefix: include/ lib/*.a share/tessdata/ manifest.edn link.rustflags .built
(require '[archives :as archives]
         '[babashka.fs :as fs]
         '[babashka.process :as p]
         '[cheshire.core :as json]
         '[clojure.edn :as edn]
         '[clojure.java.io :as io]
         '[clojure.pprint]
         '[clojure.string :as str]
         '[native.exports :as exports]
         '[ppocr.bundle :as pp]
         '[ppocr.ort :as ort]
         '[ppocr.ort-reduced :as ort-reduced]
         '[process-env :as process-env])
(import '[java.security MessageDigest])

(def pins-file "tools/native/native.edn")
(def pins (edn/read-string (slurp pins-file)))
(def cache ".cache/native")
(def args (vec *command-line-args*))
(defn flag? [f] (some #{f} args))
(defn opt [f] (second (drop-while #(not= f %) args)))

(defn die [& xs] (binding [*out* *err*] (println (str "FAIL " (apply str xs)))) (System/exit 1))

;; ------------------------------------------------------------------------------------------------ host and paths
(defn host-triple []
  (let [os (System/getProperty "os.name") arch (System/getProperty "os.arch")
        a (if (#{"aarch64" "arm64"} arch) :arm64 :x64)]
    (cond (str/includes? os "Mac") (if (= a :arm64) "aarch64-apple-darwin" "x86_64-apple-darwin")
          (str/includes? os "Linux") (if (= a :arm64) "aarch64-unknown-linux-gnu" "x86_64-unknown-linux-gnu")
          (str/includes? os "Windows") "x86_64-pc-windows-msvc"
          :else (die "unknown host " os " " arch))))

(def triple (or (opt "--triple") (host-triple)))
(defn triple-cfg [t] (or (get-in pins [:triples t]) (die "no such triple " t " in " pins-file ": " (str/join ", " (sort (keys (:triples pins)))))))
;; ------------------------------------------------------------------------------------------------ the mobile toolchains (K6, D897)
(defn mobile? [cfg] (contains? #{:android :ios} (:os cfg)))
(defn host-os [] (let [os (System/getProperty "os.name")] (cond (str/includes? os "Mac") :mac (str/includes? os "Linux") :linux :else :windows)))

(defn ndk-dir
  "The Android NDK: $ANDROID_NDK_HOME or $ANDROID_NDK_ROOT, else the newest under $ANDROID_HOME/ndk (or $ANDROID_SDK_ROOT/ndk)."
  []
  (or (some #(when (and % (fs/directory? %)) %) [(System/getenv "ANDROID_NDK_HOME") (System/getenv "ANDROID_NDK_ROOT")])
      (when-let [sdk (some #(when (and % (fs/directory? (str % "/ndk"))) %) [(System/getenv "ANDROID_HOME") (System/getenv "ANDROID_SDK_ROOT")])]
        (last (sort (map str (fs/list-dir (str sdk "/ndk"))))))
      (die "no Android NDK: set ANDROID_NDK_HOME (r28 or newer)")))

(defn ndk-revision [] (let [f (str (ndk-dir) "/source.properties")]
                        (or (some->> (when (fs/exists? f) (slurp f)) (re-find #"(?m)^Pkg\.Revision\s*=\s*(\S+)") second) (die f " has no Pkg.Revision"))))
(defn ndk-bin [] (let [tag (str (case (host-os) :mac "darwin" :linux "linux" (die "the Android NDK is used from macOS or Linux here")) "-x86_64")]
                   (str (ndk-dir) "/toolchains/llvm/prebuilt/" tag "/bin")))
(defn check-ndk! []
  (let [rev (ndk-revision) major (Integer/parseInt (first (str/split rev #"\.")))]
    (when (< major 28) (die "the Android NDK is " rev "; r28 or newer is required (16 KB page alignment by default, D884)"))
    rev))
(defn xcrun [& a] (str/trim (:out (apply p/shell {:out :string} "xcrun" a))))

(defn abs [p] (str (fs/absolutize p)))
(defn prefix-of [t] (abs (str cache "/" t)))
(defn build-root [t] (abs (str cache "/build/" t)))

;; ------------------------------------------------------------------------------------------------ hashing and fetching
(defn sha256-file [f]
  (let [md (MessageDigest/getInstance "SHA-256") buf (byte-array 65536)]
    (with-open [in (io/input-stream (io/file (str f)))]
      (loop [] (let [n (.read in buf)] (when (pos? n) (.update md buf 0 n) (recur)))))
    (apply str (map #(format "%02x" (bit-and % 0xff)) (.digest md)))))

(defn fetch! [{:keys [url sha256]} dest]
  (when-not (and (fs/exists? dest) (= sha256 (sha256-file dest)))
    (fs/create-dirs (fs/parent dest))
    (println "downloading" url)
    (p/shell "curl" "-fsSL" "--retry" "3" "-o" (str dest) url)
    (let [got (sha256-file dest)]
      (when-not (= got sha256)
        (fs/delete dest)
        (die url ": sha256 " got " is not the pinned " sha256))))
  dest)

(defn tarball [s] (fetch! s (abs (str cache "/dl/" (:archive s)))))
(defn datafile [d] (fetch! d (abs (str cache "/dl/" (:file d)))))

(defn extract! [s]
  (let [tgz (tarball s)
        dir (abs (str cache "/src/" (:dir s)))
        mark (str dir "/.sha256")]
    (when-not (and (fs/exists? mark) (= (:sha256 s) (str/trim (slurp mark))))
      (fs/delete-tree dir)
      (fs/create-dirs (str cache "/src"))
      (archives/untar! tgz (abs (str cache "/src")))
      (when-not (fs/exists? dir) (die (:archive s) " did not extract to " (:dir s)))
      (spit mark (str (:sha256 s) "\n")))
    dir))

;; ------------------------------------------------------------------------------------------------ the pin hash
(defn pin-hash []
  (let [md (MessageDigest/getInstance "SHA-256")]
    (doseq [f [pins-file "tools/native/giflib.CMakeLists.txt" "tools/native/tesseract-prefind.cmake" "tools/native/native.clj"]]
      (.update md (.getBytes (slurp f) "UTF-8")))
    (apply str (map #(format "%02x" (bit-and % 0xff)) (.digest md)))))

;; ------------------------------------------------------------------------------------------------ building
(defn cross-linux? [t] (and (= :linux (:os (get-in pins [:triples t]))) (not= t (host-triple))))
(defn cmake-args [t src bdir prefix s]
  (let [cfg (triple-cfg t)
        mac? (= :mac (:os cfg))
        sub #(str/replace % "@PREFIX@" prefix)]
    (vec (concat
          ["cmake" "-S" src "-B" bdir "-G" (:generator cfg)
           (str "-DCMAKE_INSTALL_PREFIX=" prefix)
           (str "-DCMAKE_PREFIX_PATH=" prefix)]
          (when (seq (:ignore-prefix cfg)) [(str "-DCMAKE_IGNORE_PREFIX_PATH=" (str/join ";" (:ignore-prefix cfg)))])
          (when mac? [(str "-DCMAKE_OSX_DEPLOYMENT_TARGET=" (:osx-deployment cfg)) (str "-DCMAKE_OSX_ARCHITECTURES=" (:arch cfg))])
          ;; ANDROID: the NDK's own toolchain file (sysroot, clang, -fPIC, the stripped-down find paths appended to ours); API level and ABI from native.edn
          (when (= :android (:os cfg))
            [(str "-DCMAKE_TOOLCHAIN_FILE=" (ndk-dir) "/build/cmake/android.toolchain.cmake")
             (str "-DANDROID_ABI=" (:abi cfg)) (str "-DANDROID_PLATFORM=android-" (:api cfg)) "-DANDROID_STL=c++_static"
             "-DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON"])
          ;; IOS: CMake's iOS system, the SDK by name (iphoneos / iphonesimulator), arm64, the deployment target of native.edn
          (when (= :ios (:os cfg))
            ["-DCMAKE_SYSTEM_NAME=iOS" "-DCMAKE_SYSTEM_PROCESSOR=aarch64" (str "-DCMAKE_OSX_SYSROOT=" (:sdk cfg)) (str "-DCMAKE_OSX_ARCHITECTURES=" (:arch cfg))
             (str "-DCMAKE_OSX_DEPLOYMENT_TARGET=" (:ios-deployment cfg))])
          ;; LINUX x64 FROM ANOTHER LINUX CPU (tools/spool): Debian's x86-64 cross compilers; try_run programs go through qemu-user (EMON_CROSS_EMULATOR)
          (when (cross-linux? t)
            (cond-> ["-DCMAKE_SYSTEM_NAME=Linux" "-DCMAKE_SYSTEM_PROCESSOR=x86_64"
                     "-DCMAKE_C_COMPILER=x86_64-linux-gnu-gcc" "-DCMAKE_CXX_COMPILER=x86_64-linux-gnu-g++"]
              (System/getenv "EMON_CROSS_EMULATOR") (conj (str "-DCMAKE_CROSSCOMPILING_EMULATOR=" (System/getenv "EMON_CROSS_EMULATOR")))))
          ;; GNU ld reads static archives once, in order, and Tesseract's own command-line program is linked as ... libjpeg libpng libz libtiff ...: libtiff's
          ;; 12-bit JPEG calls then have no definition. libjpeg is named again at the end (CMake puts CMAKE_CXX_STANDARD_LIBRARIES last). Only the program
          ;; needs it; the library the Rust crate links is ordered by :link-order.
          (when (and (cross-linux? t) (= "tesseract" (:id s)))
            [(str "-DCMAKE_CXX_STANDARD_LIBRARIES=" prefix "/lib/libjpeg.a")])
          ;; the assembler is a program, found on the PATH before the prefix filters above
          (when (and (= "libjpeg-turbo" (:id s)) (fs/which "nasm")) [(str "-DCMAKE_ASM_NASM_COMPILER=" (fs/which "nasm"))])
          (when-let [pi (:project-include s)] [(str "-DCMAKE_PROJECT_INCLUDE=" (abs pi))])
          (map sub (:common-cmake pins))
          (map sub (:cmake cfg))
          ;; EMON_NATIVE_NO_SIMD=1: a LOCAL verification aid for a machine without NASM building an x86 triple. libjpeg-turbo is then built without SIMD and the manifest says
          ;; so (:no-simd true); a release build (CI installs NASM and never sets this) has REQUIRE_SIMD=ON.
          (if (and (= "libjpeg-turbo" (:id s)) (= "1" (System/getenv "EMON_NATIVE_NO_SIMD")))
            (concat (remove #{"-DREQUIRE_SIMD=ON"} (map sub (:cmake s))) ["-DWITH_SIMD=OFF"])
            (map sub (:cmake s)))
          (when (mobile? cfg) (map sub (:cross-cmake s)))))))

(defn run-logged! [t what log env & cmd]
  (let [t0 (System/currentTimeMillis)
        r (apply p/shell (merge {:out (io/file log) :err :out :continue true} (process-env/options env)) cmd)]
    (when-not (zero? (:exit r))
      (println (str/join "\n" (take-last 40 (str/split-lines (slurp log)))))
      (die what " failed (" (str/join " " (take 3 cmd)) "...); log " log))
    (/ (- (System/currentTimeMillis) t0) 1000.0)))

(defn build-env [t prefix]
  ;; pkg-config sees the prefix and nothing else; Apple's libtool writes no timestamps into archives; :env of a triple is added (CMake puts $CXXFLAGS before its own defaults)
  (merge {"PKG_CONFIG_LIBDIR" (str prefix "/lib/pkgconfig") "PKG_CONFIG_PATH" "" "ZERO_AR_DATE" "1"} (:env (triple-cfg t))))

(defn remove-shared! [prefix]
  (doseq [f (concat (fs/glob (str prefix "/lib") "*.{dylib,so,so.*,dll}")
                    (fs/glob (str prefix "/bin") "*.dll"))]
    (fs/delete f))
  ;; zlib's Windows import library for its DLL is zlib.lib; the static one is zlibstatic.lib
  (when (fs/exists? (str prefix "/lib/zlib.lib")) (fs/delete (str prefix "/lib/zlib.lib"))))

;; MSVC: the Rust crate names its libraries by `#[link(name = "tesseract")]` and `"leptonica"` (host/rust/src/tess.rs), and rustc then asks for tesseract.lib
;; and leptonica.lib whatever `-l static=` says; the CMake builds install tesseract55.lib and leptonica-1.87.0.lib. Renamed once everything is built
;; (the installed CMake packages of the earlier components name the old files, and are not used after the last build).
(defn rename-windows-libs! [prefix]
  (doseq [[from to] [["tesseract55.lib" "tesseract.lib"] ["leptonica-1.87.0.lib" "leptonica.lib"]]
          :let [f (str prefix "/lib/" from)] :when (fs/exists? f)]
    (fs/move f (str prefix "/lib/" to) {:replace-existing true})))

(defn build-one! [t s jobs]
  (let [prefix (prefix-of t) bdir (str (build-root t) "/" (:id s)) log (str (build-root t) "/" (:id s) ".log")
        src (extract! s) env (build-env t prefix)]
    (fs/create-dirs (build-root t))
    (fs/delete-tree bdir)
    (when-let [cl (:cmakelists s)] (fs/copy cl (str src "/CMakeLists.txt") {:replace-existing true}))
    (print (format "  %-14s %-8s configure " (:id s) (:version s))) (flush)
    (let [a (apply run-logged! t (str (:id s) " configure") log env (cmake-args t src bdir prefix s))
          b (do (print (format "%5.1fs  build " a)) (flush)
                (apply run-logged! t (str (:id s) " build") (str log ".build") env ["cmake" "--build" bdir "--config" "Release" "--parallel" (str jobs)]))
          c (do (print (format "%5.1fs  install " b)) (flush)
                (run-logged! t (str (:id s) " install") (str log ".install") env "cmake" "--install" bdir "--config" "Release"))]
      (println (format "%5.1fs" c))
      (remove-shared! prefix))))

;; ------------------------------------------------------------------------------------------------ the libraries of a prefix
(defn lib-stem
  "The component a static library belongs to: `libpng16.a` -> png, `libjpeg-static.lib` -> jpeg, `leptonica-1.87.0.lib` -> leptonica."
  [file]
  (-> (str file)
      (str/replace #"\.(a|lib)$" "")
      (str/replace #"[-_]static$" "")
      (str/replace #"^lib(?=.)" "")
      (str/replace #"[-_.]?[0-9][0-9.]*$" "")
      (str/replace #"^zlibstatic$" "z")
      (str/replace #"^zlib$" "z")))

(defn static-libs [prefix]
  (sort (map fs/file-name (fs/glob (str prefix "/lib") "*.{a,lib}"))))

;; the name after `-l static=`: the linker adds `lib` and `.a` itself on Unix, and `.lib` only on MSVC (libwebp.lib stays `libwebp`)
(defn link-name [file win?] (cond-> (str/replace file #"\.(a|lib)$" "") (not win?) (str/replace #"^lib(?=.)" "")))

(defn write-manifest! [t prefix secs ndk]
  (let [cfg (triple-cfg t)
        files (static-libs prefix)
        by-stem (into {} (map (juxt lib-stem identity)) files)
        order (or (get-in pins [:link-order-os (:os cfg)]) (:link-order pins))
        missing (remove by-stem order)]
    (when (seq missing) (die "no static library for " (str/join ", " missing) " in " prefix "/lib"))
    (let [names (mapv #(link-name (by-stem %) (= :windows (:os cfg))) order)
          flags (str/join " " (concat [(str "-L native=" prefix "/lib")]
                                      (map #(str "-l static=" %) names)
                                      (map #(str "-l " %) (:cxx-runtime cfg))))]
      (spit (str prefix "/link.rustflags") (str flags "\n"))
      (fs/create-dirs (str prefix "/share/tessdata"))
      (doseq [d (:data pins)] (fs/copy (datafile d) (str prefix "/share/tessdata/" (:file d)) {:replace-existing true}))
      (spit (str prefix "/manifest.edn")
            (with-out-str
              (clojure.pprint/pprint
               {:triple t :pin-hash (pin-hash) :build-seconds (Math/round (double secs))
                :no-simd (= "1" (System/getenv "EMON_NATIVE_NO_SIMD"))
                :toolchain (cond (= :android (:os cfg)) {:ndk ndk :abi (:abi cfg) :api (:api cfg)}
                                 (= :ios (:os cfg)) {:sdk (:sdk cfg) :ios-deployment (:ios-deployment cfg) :xcode (xcrun "--sdk" (:sdk cfg) "--show-sdk-version")})
                :versions (into {} (map (juxt :id :version)) (:sources pins))
                :link-order names :cxx-runtime (:cxx-runtime cfg)
                :libs (vec (for [f files] {:file f :bytes (fs/size (str prefix "/lib/" f)) :sha256 (sha256-file (str prefix "/lib/" f))}))
                :tessdata (vec (for [d (:data pins)] {:file (:file d) :sha256 (:sha256 d)}))}))))))

;; ------------------------------------------------------------------------------------------------ the audit
(defn- nm-tool
  ([] (nm-tool nil))
  ([t]
   ;; the NDK's llvm-nm reads ELF archives (Apple's nm does not)
   (if (and t (= :android (:os (triple-cfg t))))
     [(str (ndk-bin) "/llvm-nm") "-A"]
     (some (fn [c] (when (fs/which (first c)) c))
           [["nm" "-A"] ["llvm-nm" "-A"] ["dumpbin" "/symbols" "/nologo"]]))))

(defn- tokens [line] (remove str/blank? (str/split line #"\s+")))
(defn- lib-token? [tok] (or (re-find #"^-l." tok) (re-find #"\.(a|lib|so|dylib|dll)(\.[0-9]+)*$" tok)))
(defn- lib-token-name [tok] (if (str/starts-with? tok "-l") (subs tok 2) (fs/file-name (str/replace tok "\"" ""))))

(defn audit
  "Findings [:fail|:ok|:note msg] for the install prefix and build tree of `t`."
  [t prefix bdir]
  (let [out (atom []) fail! #(swap! out conj [:fail (apply str %&)]) ok! #(swap! out conj [:ok (apply str %&)])
        note! #(swap! out conj [:note (apply str %&)])
        nfail #(count (filter (comp #{:fail} first) @out))
        deny-libs (re-pattern (get-in pins [:deny :libs]))
        deny-syms (re-pattern (get-in pins [:deny :symbols]))
        deny-paths (re-pattern (get-in pins [:deny :paths]))
        os (:os (triple-cfg t))
        allowed (set (concat (mapcat :libs (:sources pins)) (mapcat #(get-in % [:libs-os os]) (:sources pins))))
        required (set (mapcat :libs (:sources pins)))]
    (if-not (fs/exists? (str prefix "/lib"))
      (fail! prefix "/lib does not exist: nothing is built for " t)
      (do
        ;; 1. static only, and only the listed libraries
        (let [b (nfail)
              shared (concat (fs/glob (str prefix "/lib") "*.{dylib,so,so.*,dll,tbd}") (fs/glob (str prefix "/bin") "*.dll"))
              all-files (remove fs/directory? (fs/glob (str prefix "/lib") "*"))]
          (doseq [f shared] (fail! (fs/relativize prefix f) ": a shared library in the prefix; everything must be static"))
          (doseq [f all-files
                  :let [n (fs/file-name f)]
                  :when (re-find #"\.(a|lib)$" n)]
            (when-not (allowed (lib-stem n))
              (fail! "lib/" n ": a static library no pinned component installs (" (lib-stem n) "); nothing is taken from the machine"))
            (when (re-find deny-libs n) (fail! "lib/" n ": an excluded library")))
          (when (= b (nfail)) (ok! (str "lib/ holds only the listed static libraries (" (str/join " " (static-libs prefix)) ")"))))
        ;; 2. every listed component is there
        (let [b (nfail) have (set (map lib-stem (static-libs prefix)))]
          (doseq [l required] (when-not (have l) (fail! "no static library for " l " in " prefix "/lib")))
          (when (= b (nfail)) (ok! (str "all " (count required) " libraries of the pins are present"))))
        ;; 3. symbols
        (let [b (nfail) tool (nm-tool t)]
          (if-not tool
            (fail! "no nm, llvm-nm or dumpbin on the PATH: the symbols cannot be inspected")
            (let [nsyms (atom 0)]
              (doseq [f (static-libs prefix)
                      :let [r (apply p/shell {:out :string :err :string :continue true} (concat tool [(str prefix "/lib/" f)]))
                            lines (str/split-lines (str (:out r)))]]
                (when-not (zero? (:exit r)) (fail! (first tool) " failed on lib/" f ": " (str/trim (str (:err r)))))
                (swap! nsyms + (count lines))
                (when-let [hit (first (filter #(re-find deny-syms %) lines))]
                  (fail! "lib/" f ": an excluded symbol (" (str/trim hit) ")")))
              (when (= b (nfail)) (ok! (str "no jbig2dec, JBIG-KIT, OpenJPEG, lzma, zstd, lerc, deflate, archive or curl symbol in " (count (static-libs prefix))
                                            " libraries (" @nsyms " " (first tool) " lines)"))))))
        ;; 4. the pkg-config files
        (let [b (nfail)]
          (doseq [f (fs/glob (str prefix "/lib/pkgconfig") "*.pc")
                  line (str/split-lines (slurp (str f)))
                  :when (re-find #"^(Libs|Libs\.private|Requires|Requires\.private|Cflags)\s*:" line)
                  tok (tokens (second (str/split line #":" 2)))
                  :when (or (and (lib-token? tok) (re-find deny-libs (lib-token-name tok))) (re-find deny-libs tok))]
            (fail! (fs/relativize prefix f) ": names an excluded library: " (str/trim line)))
          (when (= b (nfail)) (ok! "no excluded library in the .pc files")))
        ;; 5. the build trees: CMake caches and link lines
        (let [b (nfail) n (atom 0)]
          (when (fs/exists? bdir)
            (doseq [f (fs/glob bdir "**/CMakeCache.txt")
                    line (str/split-lines (slurp (str f)))
                    :when (and (re-find #":(FILEPATH|PATH|STRING)=" line) (not (re-find #"-NOTFOUND" line)))]
              (swap! n inc)
              ;; a tool (pkg-config, a compiler, ar) may live in Homebrew; a library, header or package directory may not
              (when (and (re-find deny-paths line)
                         (not (re-find #"^[^:=]*(EXECUTABLE|PROGRAM|_COMPILER|_AR:|RANLIB|_NM:|_LINKER|_COMMAND|_TOOL|OBJDUMP|_STRIP|ADDR2LINE|DLLTOOL|OBJCOPY|READELF)" line)))
                (fail! (fs/relativize bdir f) ": a path of the machine's own libraries: " (str/trim line)))
              (let [v (second (str/split line #"=" 2))]
                (when (and v (re-find #"\.(a|lib|dylib|so|tbd)$" v) (allowed (lib-stem (fs/file-name v))) (not (str/starts-with? (str/lower-case (str/replace v "\\" "/")) (str/lower-case (str/replace (str prefix) "\\" "/")))))
                  (fail! (fs/relativize bdir f) ": a pinned component found OUTSIDE the prefix: " (str/trim line)))
                (when (and v (re-find deny-libs (fs/file-name (str/replace (str v) #"[;\"]" " "))) (re-find #"\.(a|lib|so|dylib)$" (str v)))
                  (fail! (fs/relativize bdir f) ": an excluded library in the cache: " (str/trim line)))))
            (doseq [f (concat (fs/glob bdir "**/link.txt") (fs/glob bdir "**/build.ninja"))
                    line (str/split-lines (slurp (str f)))
                    tok (tokens line)
                    :when (lib-token? tok)]
              (swap! n inc)
              (when (re-find deny-libs (lib-token-name tok)) (fail! (fs/relativize bdir f) ": a link line names an excluded library: " tok))
              (when (re-find deny-paths tok) (fail! (fs/relativize bdir f) ": a link line names the machine's libraries: " tok))))
          (if (fs/exists? bdir)
            (when (= b (nfail)) (ok! (str "no excluded library and no system path in the CMake caches and link lines of " bdir " (" @n " entries)")))
            (note! (str bdir " is absent (a restored cache): caches and link lines not inspected"))))
        ;; 6. Leptonica's configuration said what was linked
        (let [b (nfail) f (str prefix "/lib/pkgconfig/lept.pc")]
          (when (fs/exists? f)
            (let [s (slurp f)]
              (doseq [w ["jp2k" "openjp2" "jbig"] :when (re-find (re-pattern (str "(?i)" w)) s)] (fail! "lept.pc names " w))))
          (when (= b (nfail)) (ok! "lept.pc names no JPEG 2000 or JBIG library")))))
    @out))

(defn report! [findings]
  (doseq [[k m] findings] (println (case k :ok "  ok  " :note "  note" :fail "  FAIL") m))
  (zero? (count (filter (comp #{:fail} first) findings))))

;; ------------------------------------------------------------------------------------------------ the audit of a mobile LIBRARY (K6, D897)
;; `bb mobile` ships, per triple, the core dynamic library and (K2, D899) the Tesseract adapter library. What must hold of it, checked on the file (not on how it was made):
;;   Android .so   an ELF of the right machine; SONAME libemon.so; every LOAD segment aligned to 16 KB (Google Play requires it of 64-bit apps; the pinned pdfium
;;                 of 64-bit ABIs is held to it too) and GNU_RELRO ending on a 16 KB boundary or alone in its segment (developer.android.com/guide/practices/page-sizes);
;;                 no executable stack; NEEDED is libc.so, libm.so and libdl.so and nothing else (no libc++_shared.so: the C++ runtime is inside); no undefined libc++ or
;;                 libstdc++ symbol; the exported (dynamic, defined) symbols are the functions of emon.h exactly; no excluded (jbig2dec, JBIG-KIT, OpenJPEG ...) symbol
;;   iOS .dylib    one arm64 slice; platform IOS or IOSSIMULATOR as the triple says; minos at most the deployment target; install name @rpath/libemon.dylib; it loads
;;                 only /usr/lib and /System/Library; exports = emon.h exactly; no excluded symbol
(defn- llvm [tool] (str (ndk-bin) "/" tool))
(defn- run-out [& cmd] (let [r (apply p/shell {:out :string :err :string :continue true} (map str cmd))] (str (:out r) (:err r))))
(defn- hex [x] (Long/parseLong (str/replace (str x) #"^0x" "") 16))

(defn- elf-segments
  "[{:type :off :vaddr :filesz :memsz :flags :align}] of `llvm-readelf -lW`."
  [file]
  (for [line (str/split-lines (run-out (llvm "llvm-readelf") "-lW" file))
        :let [t (tokens line)]
        :when (and (seq t) (#{"LOAD" "GNU_RELRO" "GNU_STACK"} (first t)) (re-find #"^0x" (str (second t))))]
    (let [[ty off va _ fsz msz & more] t
          flags (apply str (take-while #(re-matches #"[RWE]" %) more))]
      {:type ty :off (hex off) :vaddr (hex va) :filesz (hex fsz) :memsz (hex msz) :flags flags :align (hex (last t))})))

(defn audit-android-lib
  "Findings for an Android shared library. :page is the alignment it must have (0x4000 for the 64-bit ABIs and the library we build, 0x1000 allowed for the 32-bit pdfium
  :needed-ok are the NEEDED names allowed; :exports the exact export list or nil (not checked: pdfium's)."
  [file {:keys [machine page needed-ok exports soname]}]
  (let [out (atom []) fail! #(swap! out conj [:fail (apply str %&)]) ok! #(swap! out conj [:ok (apply str %&)])
        name (fs/file-name file) deny-syms (re-pattern (get-in pins [:deny :symbols]))
        hdr (run-out (llvm "llvm-readelf") "-h" file)]
    (if-not (re-find (re-pattern (str "Machine:\\s+" machine)) hdr)
      (fail! name ": not an ELF of machine " machine ":\n" (str/trim hdr))
      (let [segs (elf-segments file) loads (filter #(= "LOAD" (:type %)) segs)
            dyn (run-out (llvm "llvm-readelf") "-d" file)
            needed (set (map second (re-seq #"\(NEEDED\)\s+Shared library: \[([^\]]+)\]" dyn)))
            sn (second (re-find #"\(SONAME\)\s+Library soname: \[([^\]]+)\]" dyn))
            b (count (filter (comp #{:fail} first) @out))]
        (when (empty? loads) (fail! name ": no LOAD segment"))
        (doseq [l loads :when (< (:align l) page)]
          (fail! name ": a LOAD segment is aligned to 0x" (Long/toHexString (:align l)) ", not 0x" (Long/toHexString page) " (16 KB pages)"))
        (doseq [r (filter #(= "GNU_RELRO" (:type %)) segs)
                :let [end (+ (:vaddr r) (:memsz r))
                      enclosing (first (filter #(and (<= (:vaddr %) (:vaddr r)) (>= (+ (:vaddr %) (:memsz %)) end)) loads))]
                :when (and (not= 0 (mod end 0x4000)) enclosing (not= end (+ (:vaddr enclosing) (:memsz enclosing))))]
          (fail! name ": GNU_RELRO ends at 0x" (Long/toHexString end) ", not on a 16 KB boundary, and writable data follows it in its segment"))
        (doseq [s segs :when (and (= "GNU_STACK" (:type s)) (str/includes? (:flags s) "E"))] (fail! name ": an executable stack"))
        (when (= b (count (filter (comp #{:fail} first) @out)))
          (ok! (str name ": " (count loads) " LOAD segments aligned to 0x" (Long/toHexString (apply min (map :align loads))) ", RELRO and stack fine")))
        (when soname (if (= soname sn) (ok! (str name ": SONAME " sn)) (fail! name ": SONAME is " (pr-str sn) ", not " soname)))
        (let [b (count (filter (comp #{:fail} first) @out))]
          (doseq [n needed :when (not (needed-ok n))] (fail! name ": needs " n " (only " (str/join ", " (sort needed-ok)) " may be loaded)"))
          (when (= b (count (filter (comp #{:fail} first) @out))) (ok! (str name ": loads only " (str/join ", " (sort needed)) ))))
        (let [und (run-out (llvm "llvm-nm") "-D" "--undefined-only" file)
              def (run-out (llvm "llvm-nm") "-D" "--defined-only" file)
              syms (fn [txt] (into (sorted-set) (keep #(when-let [m (re-find #"^(?:[0-9a-f]+\s+)?[A-Za-z]\s+(\S+)" (str/trim %))] (second (re-find #"([^\s@]+)$" (str/trim %)))) (str/split-lines txt))))
              u (syms und) d (syms def)
              b (count (filter (comp #{:fail} first) @out))]
          (doseq [x u :when (re-find #"^(_ZNSt|_ZSt|_ZNKSt|_ZTVN10__cxxabiv|_Znw|_Zna|_Zdl|_Zda|__gxx_personality)" x)]
            (fail! name ": an undefined C++ runtime symbol (" x "): libc++ must be linked statically"))
          (doseq [x (concat u d) :when (re-find deny-syms x)] (fail! name ": an excluded symbol (" x ")"))
          (when (= b (count (filter (comp #{:fail} first) @out))) (ok! (str name ": no undefined C++ runtime symbol, no excluded symbol (" (count u) " undefined, " (count d) " defined)")))
          (when exports
            (let [missing (remove d exports) extra (remove exports d) b (count (filter (comp #{:fail} first) @out))]
              (when (seq missing) (fail! name ": emon.h declares what the library does not export: " (str/join " " (take 8 missing))))
              (when (seq extra) (fail! name ": exports what emon.h does not declare: " (str/join " " (sort extra))))
              (when (= b (count (filter (comp #{:fail} first) @out))) (ok! (str name ": exports exactly the " (count exports) " functions of emon.h")))))))
      )
    @out))

(defn audit-ios-lib
  "Findings for an iOS dylib. :platform IOS or IOSSIMULATOR, :minos-max a version string (\"13.0\"), :install-name, :exports or nil."
  [file {:keys [platform minos-max install-name exports]}]
  (let [out (atom []) fail! #(swap! out conj [:fail (apply str %&)]) ok! #(swap! out conj [:ok (apply str %&)])
        name (fs/file-name file) deny-syms (re-pattern (get-in pins [:deny :symbols]))
        nfail #(count (filter (comp #{:fail} first) @out))
        archs (str/trim (run-out "lipo" "-archs" file))
        vt (run-out "vtool" "-show-build" file)
        plat (second (re-find #"platform (\S+)" vt)) minos (second (re-find #"minos (\S+)" vt))
        ver (fn [v] (mapv #(Integer/parseInt %) (str/split (str v) #"\.")))
        idname (str/trim (second (str/split-lines (run-out "otool" "-D" file))))
        deps (rest (map #(first (tokens %)) (rest (str/split-lines (run-out "otool" "-L" file)))))
        b (nfail)]
    (when-not (= "arm64" archs) (fail! name ": architectures " (pr-str archs) ", not arm64 alone"))
    (when-not (= platform plat) (fail! name ": platform " plat ", not " platform))
    (when (and minos-max (pos? (compare (ver minos) (ver minos-max)))) (fail! name ": minos " minos " is above " minos-max))
    (when (and install-name (not= install-name idname)) (fail! name ": install name " (pr-str idname) ", not " install-name))
    (when (= b (nfail)) (ok! (str name ": arm64, platform " plat ", minos " minos ", install name " idname)))
    (let [b (nfail)]
      (doseq [d deps :when (not (re-find #"^(/usr/lib/|/System/Library/)" d))] (fail! name ": loads " d " (only /usr/lib and /System/Library may be loaded)"))
      (when (= b (nfail)) (ok! (str name ": loads only system libraries (" (str/join ", " (map #(fs/file-name %) deps)) ")"))))
    (let [b (nfail)
          syms (fn [txt] (into (sorted-set) (keep #(second (re-find #"^_?(\S+)$" (str/trim %))) (str/split-lines txt))))
          d (syms (run-out "nm" "-gUj" file)) u (syms (run-out "nm" "-gu" file))]
      (doseq [x (concat u d) :when (re-find deny-syms x)] (fail! name ": an excluded symbol (" x ")"))
      (when exports
        (let [missing (remove d exports) extra (remove exports d)]
          (when (seq missing) (fail! name ": emon.h declares what the library does not export: " (str/join " " (take 8 missing))))
          (when (seq extra) (fail! name ": exports what emon.h does not declare: " (str/join " " (sort extra))))))
      (when (= b (nfail)) (ok! (str name ": " (if exports (str "exports exactly the " (count exports) " functions of emon.h") (str (count d) " exported symbols")) ", no excluded symbol"))))
    @out))

(defn audit-mobile-lib
  "The shipped libraries of a mobile triple (`bb mobile`): the core library (exports = emon.h), pdfium, and (K2, D899) the Tesseract adapter library (exports = emon_ocr_adapter_v1
  and nothing else; the C++ runtime inside, as Tesseract needs it) and, on iOS (K8, D901), the Apple Vision adapter library. [] when it has not been built (the caller notes that)."
  [t dir]
  (let [cfg (triple-cfg t) android? (= :android (:os cfg))
        lib (str dir "/lib/" (if android? "libemon.so" "libemon.dylib"))
        ad (str dir "/lib/emon/adapters/" (if android? "libemon_ocr_tesseract.so" "libemon_ocr_tesseract.dylib"))
        pd (str dir "/lib/" (if android? "libpdfium.so" "libpdfium.dylib"))
        vad (str dir "/lib/emon/adapters/libemon_ocr_vision.dylib") ; Apple Vision (K8, D901): iOS only
        pp-name (pp/adapter-name t)
        pp-ad (str dir "/" pp/adapter-dir "/" pp-name)
        exports (exports/header-functions)]
    (cond
      (not (fs/exists? lib)) nil
      android?
      (let [machine ({"arm64" "AArch64" "arm" "ARM" "x86_64" "Advanced Micro Devices X86-64"} (:arch cfg))
            sys #{"libc.so" "libm.so" "libdl.so"}
            wide? (not= "arm" (:arch cfg))
            ort-name "libonnxruntime.so"
            runtime (str dir "/" pp/adapter-dir "/" ort-name)
            ;; the mobile PP adapter's runtime is the REDUCED build (D932), from the pinned source: its manifest (size and SHA-256 of the file `bb ort-reduced` made) is the pin
            pin (try (let [m (ort/reduced-manifest t)] {:bytes (:bytes m) :sha256 (:sha256 m)}) (catch Exception _ nil))]
        (concat (audit-android-lib lib {:machine machine :page 0x4000 :needed-ok sys :exports exports :soname "libemon.so"})
                (when (fs/exists? ad) (audit-android-lib ad {:machine machine :page 0x4000 :needed-ok sys :exports #{"emon_ocr_adapter_v1"} :soname "libemon_ocr_tesseract.so"}))
                (audit-android-lib pp-ad {:machine machine :page 0x4000 :needed-ok (conj sys ort-name) :exports #{"emon_ocr_adapter_v1"} :soname pp-name})
                (when-not (str/includes? (run-out (llvm "llvm-readelf") "-d" pp-ad) (str "Shared library: [" ort-name "]"))
                  [[:fail (str pp-name ": does not depend on " ort-name)]])
                (if (and pin (fs/regular-file? runtime) (= (:bytes pin) (fs/size runtime)) (= (:sha256 pin) (ort/sha-file runtime)))
                  (audit-android-lib runtime {:machine machine :page 0x4000 :needed-ok (conj sys "liblog.so") :soname ort-name})
                  [[:fail (str ort-name ": missing or differs from the reduced build of `bb ort-reduced --triple " t "`")]])
                ;; pdfium: upstream's own build; 16 KB for the 64-bit ABIs Google Play requires it of, loads only the system's
                (when (fs/exists? pd) (audit-android-lib pd {:machine machine :page (if wide? 0x4000 0x1000) :needed-ok sys :soname "libpdfium.so"}))))
      :else
      (let [plat (if (= "iphoneos" (:sdk cfg)) "IOS" "IOSSIMULATOR")]
        (concat (audit-ios-lib lib {:platform plat :minos-max (:ios-deployment cfg) :install-name "@rpath/libemon.dylib" :exports exports})
                (when (fs/exists? ad) (audit-ios-lib ad {:platform plat :minos-max (:ios-deployment cfg) :install-name "@rpath/libemon_ocr_tesseract.dylib" :exports #{"emon_ocr_adapter_v1"}}))
                ;; the Vision adapter: the same rules (one arm64 slice, the platform, the deployment target, system libraries only, exactly the one export of emon_adapter.h)
                (when (fs/exists? vad) (audit-ios-lib vad {:platform plat :minos-max (:ios-deployment cfg) :install-name "@rpath/libemon_ocr_vision.dylib" :exports #{"emon_ocr_adapter_v1"}}))
                (if (fs/regular-file? pp-ad)
                  (audit-ios-lib pp-ad {:platform plat :minos-max pp/ios-deployment :install-name (str "@rpath/" pp-name) :exports #{"emon_ocr_adapter_v1"}})
                  [[:fail (str "missing " pp-name)]])
                ;; pdfium: upstream's own build (iOS 17.0), install name rewritten by `bb pdfium-fetch`
                (when (fs/exists? pd) (audit-ios-lib pd {:platform plat :minos-max "17.0" :install-name "@rpath/libpdfium.dylib"})))))))

;; ------------------------------------------------------------------------------------------------ licence texts
(defn licences! [check?]
  (let [bad (atom 0)
        put! (fn [out content]
               (let [dst (str "release/licenses/" out)]
                 (if check?
                   (if (and (fs/exists? dst) (= content (slurp dst)))
                     (println "  ok  " out)
                     (do (swap! bad inc) (println "  FAIL" out "differs from its source (or is missing); bb native --licenses")))
                   (do (spit dst content) (println "  wrote" out)))))
        srcs (into {} (map (juxt :id identity)) (:sources pins))]
    (doseq [{:keys [out source file]} (:licence-texts pins)]
      (let [dir (extract! (get srcs source))]
        (put! out (slurp (str dir "/" file)))))
    (let [{:keys [platform texts]} (:pdfium-licences pins)
          ver (:version (edn/read-string (slurp "tools/pdfium/pdfium.edn")))
          dir-of (fn [plat] (str ".cache/pdfium/" (str/replace ver "/" "-") "/" plat))]
      ;; a text may name the platform archive it is taken from (:platform); the others come from the pinned linux-x64 one
      (doseq [{:keys [out file] :as t} texts
              :let [plat (or (:platform t) platform) d (dir-of plat)]]
        (when-not (fs/exists? (str d "/.verified")) (p/shell "bb" "tools/pdfium/fetch.clj" "--platform" plat "--no-current"))
        (put! out (slurp (str d "/" file)))))
    (when (pos? @bad) (System/exit 1))))

;; ------------------------------------------------------------------------------------------------ --check
(defn check! []
  (ort/check-pins!)
  (ort-reduced/check-pins!)
  (let [bad (atom 0) f! (fn [& xs] (swap! bad inc) (println "  FAIL" (apply str xs)))
        pdf (edn/read-string (slurp "tools/pdfium/pdfium.edn"))
        wf (when (fs/exists? ".github/workflows/native.yml") (slurp ".github/workflows/native.yml"))]
    (doseq [s (:sources pins)]
      (when-not (re-matches #"[0-9a-f]{64}" (str (:sha256 s))) (f! (:id s) ": sha256 is not 64 hex digits"))
      (when-not (re-find #"^https://" (:url s)) (f! (:id s) ": url is not https"))
      (when-not (str/includes? (:archive s) (:version s)) (f! (:id s) ": archive name lacks the version")))
    (doseq [d (:data pins)] (when-not (re-matches #"[0-9a-f]{64}" (str (:sha256 d))) (f! (:id d) ": sha256 is not 64 hex digits")))
    (doseq [[t c] (:triples pins)]
      (when-not (get-in pdf [:platforms (:pdfium c)]) (f! t ": pdfium platform " (:pdfium c) " is not pinned in tools/pdfium/pdfium.edn"))
      (let [o (ort/platform t)]
        (when-not o (f! t ": no ONNX Runtime pin in tools/ppocr/runtimes.edn"))
        (when (and o (:abi c) (not= (:abi c) (:abi o))) (f! t ": the ONNX Runtime pin is for ABI " (:abi o) ", not " (:abi c))))
      (when-not wf (f! ".github/workflows/native.yml is missing"))
      (when wf
        (when-not (str/includes? wf t) (f! "native.yml does not name the triple " t))
        (when-not (str/includes? wf (:runner c)) (f! "native.yml does not name the runner " (:runner c) " (" t ")"))))
    (when-not (get-in pdf [:platforms "wasm" :sha256]) (f! "pdfium.edn has no wasm pin"))
    (let [stems (set (mapcat :libs (:sources pins))) os-stems (set (concat stems (mapcat #(mapcat val (:libs-os %)) (:sources pins))))]
      (doseq [l (:link-order pins)] (when-not (stems l) (f! "link-order names " l ", which no source installs")))
      (doseq [[os order] (:link-order-os pins) l order] (when-not (os-stems l) (f! "link-order-os " os " names " l ", which no source installs")))
      ;; the mobile triples (K6, D897) are cross-compiled: every one names its toolchain and where its pdfium and Rust target come from
      (doseq [[t c] (:triples pins) :when (#{:android :ios} (:os c))]
        (when-not (and (:rust c) (seq (:cross-from c))) (f! t ": a mobile triple needs :rust and :cross-from"))
        (when (and (= :android (:os c)) (not (and (:abi c) (:api c)))) (f! t ": an Android triple needs :abi and :api"))
        (when (and (= :ios (:os c)) (not (and (:sdk c) (:ios-deployment c)))) (f! t ": an iOS triple needs :sdk and :ios-deployment"))))
    (doseq [{:keys [out]} (:licence-texts pins)] (when-not (fs/exists? (str "release/licenses/" out)) (f! "release/licenses/" out " is not vendored (bb native --licenses)")))
    (doseq [{:keys [out]} (:texts (:pdfium-licences pins))] (when-not (fs/exists? (str "release/licenses/" out)) (f! "release/licenses/" out " is not vendored (bb native --licenses)")))
    (if (zero? @bad)
      (println "  ok   native.edn:" (count (:sources pins)) "sources and" (count (:data pins)) "data files pinned with sha256," (count (:triples pins))
               "triples each with a runner in native.yml, a pdfium pin and an ONNX Runtime pin, wasm pinned, every licence text vendored")
      (System/exit 1))))

;; ------------------------------------------------------------------------------------------------ --self-test
(defn self-test! []
  (let [cc (or (fs/which "cc") (fs/which "clang") (fs/which "gcc")) ar (fs/which "ar")]
    (if-not (and cc ar (not= :windows (:os (triple-cfg (host-triple)))))
      (println "  SKIP --self-test needs cc and ar (it builds the planted libraries)")
      (let [tmp (str (fs/create-temp-dir {:prefix "native-selftest"}))
            fails (atom 0)
            mk-lib (fn [prefix name sym]
                     (let [c (str tmp "/" name ".c") o (str tmp "/" name ".o") a (str prefix "/lib/lib" name ".a")]
                       (fs/create-dirs (str prefix "/lib"))
                       (spit c (str "int " sym "(void) { return 1; }\n"))
                       (p/shell (str cc) "-c" c "-o" o)
                       (fs/delete-if-exists a)
                       (p/shell (str ar) "rcs" a o)))
            fresh (fn [tag]
                    (let [p (str tmp "/" tag)]
                      (fs/create-dirs (str p "/lib/pkgconfig"))
                      (doseq [s (:sources pins) l (:libs s)] (mk-lib p l (str "ok_" (str/replace l "-" "_") "_fn")))
                      p))
            run (fn [p] (audit (host-triple) p (str p "/build")))
            expect (fn [what p pattern]
                     (let [fs* (run p) hit (some (fn [[k m]] (and (= k :fail) (re-find pattern m))) fs*)]
                       (if hit (println "  ok   planted:" what) (do (swap! fails inc) (println "  FAIL planted but not named:" what)))))
            clean (fresh "clean")]
        (if (every? (comp #{:ok :note} first) (run clean))
          (println "  ok   a prefix of only the listed static libraries passes")
          (do (swap! fails inc) (println "  FAIL the clean prefix does not pass:") (report! (run clean))))
        (let [p (fresh "jbig2dec-symbol")] (mk-lib p "z" "jbig2_ctx_new") (expect "a jbig2dec symbol (jbig2_ctx_new) in libz.a" p #"excluded symbol"))
        (let [p (fresh "jbigkit-symbol")] (mk-lib p "tiff" "jbg_enc_init") (expect "a JBIG-KIT symbol (jbg_enc_init) in libtiff.a" p #"excluded symbol"))
        (let [p (fresh "openjpeg-symbol")] (mk-lib p "leptonica" "opj_decode") (expect "an OpenJPEG symbol (opj_decode) in libleptonica.a" p #"excluded symbol"))
        (let [p (fresh "lib-jbig2dec")] (mk-lib p "jbig2dec" "x_fn") (expect "libjbig2dec.a in the prefix" p #"jbig2dec"))
        (let [p (fresh "lib-openjp2")] (mk-lib p "openjp2" "x_fn") (expect "libopenjp2.a in the prefix" p #"openjp2"))
        (let [p (fresh "lib-unlisted")] (mk-lib p "lzma" "x_fn") (expect "libxz-style libzma.a, a library no pin installs" p #"no pinned component"))
        (let [p (fresh "shared")] (spit (str p "/lib/libpng16.dylib") "x") (expect "a shared libpng16.dylib" p #"shared library"))
        (let [p (fresh "missing")] (fs/delete (str p "/lib/libgif.a")) (expect "libgif.a missing" p #"no static library for gif"))
        (let [p (fresh "pc")] (spit (str p "/lib/pkgconfig/lept.pc") "Libs: -L/x -lleptonica\nLibs.private: -ljbig2dec -lm\n") (expect "-ljbig2dec in lept.pc" p #"\.pc: names an excluded"))
        (let [p (fresh "pc-jp2k")] (spit (str p "/lib/pkgconfig/lept.pc") "Requires.private: libopenjp2\n") (expect "libopenjp2 in lept.pc" p #"excluded library|JPEG 2000"))
        (let [p (fresh "cache")]
          (fs/create-dirs (str p "/build/leptonica"))
          (spit (str p "/build/leptonica/CMakeCache.txt") "PNG_LIBRARY_RELEASE:FILEPATH=/opt/homebrew/lib/libpng.dylib\n")
          (expect "a Homebrew libpng in a CMakeCache" p #"machine's own libraries"))
        (let [p (fresh "cache-outside")]
          (fs/create-dirs (str p "/build/leptonica"))
          (spit (str p "/build/leptonica/CMakeCache.txt") "PNG_LIBRARY_RELEASE:FILEPATH=/elsewhere/libpng16.a\n")
          (expect "a libpng16.a found outside the prefix" p #"OUTSIDE the prefix"))
        (let [p (fresh "cache-lib")]
          (fs/create-dirs (str p "/build/tiff"))
          (spit (str p "/build/tiff/CMakeCache.txt") "JBIG_LIBRARY:FILEPATH=/somewhere/libjbig.a\n")
          (expect "libjbig.a in a CMakeCache" p #"excluded library in the cache"))
        (let [p (fresh "linktxt")]
          (fs/create-dirs (str p "/build/tesseract"))
          (spit (str p "/build/tesseract/link.txt") "c++ -o tesseract a.o -ljbig2dec -lpng16\n")
          (expect "-ljbig2dec in a link.txt" p #"link line names an excluded"))
        (let [p (fresh "linkpath")]
          (fs/create-dirs (str p "/build/tesseract"))
          (spit (str p "/build/tesseract/link.txt") "c++ -o tesseract a.o /opt/homebrew/lib/libwebp.a\n")
          (expect "/opt/homebrew/lib/libwebp.a in a link.txt" p #"machine's libraries"))
        ;; THE MOBILE LIBRARY AUDIT (K6, D897): small shared libraries built with the NDK or Xcode, one plant each (skipped where the toolchain is not)
        (let [expect-lib (fn [what findings pattern]
                           (if (some (fn [[k m]] (and (= k :fail) (re-find pattern m))) findings)
                             (println "  ok   planted:" what)
                             (do (swap! fails inc) (println "  FAIL planted but not named:" what))))
              sh! (fn [& c] (apply p/shell {:out :string :err :string} (map str c)))
              src (fn [n body] (let [f (str tmp "/" n)] (spit f body) f))]
          (if-let [ndk (try (ndk-bin) (catch Throwable _ nil))]
            (when (fs/exists? (str ndk "/aarch64-linux-android24-clang"))
              (let [cc (str ndk "/aarch64-linux-android24-clang") cxx (str ndk "/aarch64-linux-android24-clang++")
                    c1 (src "lib1.c" "int f_ok(void) { return 1; }\n")
                    mk (fn [out srcf & flags] (apply sh! (concat [cc "-shared" "-o" (str tmp "/" out) srcf] flags)) (str tmp "/" out))
                    page16 ["-Wl,-z,max-page-size=16384" "-Wl,-z,common-page-size=16384" "-Wl,-soname,libx.so"]
                    opts {:machine "AArch64" :page 0x4000 :needed-ok #{"libc.so" "libm.so" "libdl.so"} :exports #{"f_ok"} :soname "libx.so"}
                    good (apply mk "good.so" c1 page16)]
                (if (every? (comp #{:ok} first) (audit-android-lib good opts))
                  (println "  ok   a 16 KB aligned library that needs libc, exports what is declared and has the soname passes")
                  (do (swap! fails inc) (println "  FAIL the clean Android library does not pass:") (report! (audit-android-lib good opts))))
                (expect-lib "a 4 KB aligned library" (audit-android-lib (mk "page4.so" c1 "-Wl,-z,max-page-size=4096" "-Wl,-z,common-page-size=4096" "-Wl,-soname,libx.so") opts) #"aligned to 0x1000")
                (expect-lib "a wrong soname" (audit-android-lib (mk "soname.so" c1 "-Wl,-z,max-page-size=16384" "-Wl,-soname,liboops.so") opts) #"SONAME")
                (expect-lib "an extra export" (audit-android-lib (apply mk "extra.so" (src "lib2.c" "int f_ok(void){return 1;}\nint f_extra(void){return 2;}\n") page16) opts) #"exports what emon.h does not declare")
                (expect-lib "a missing export" (audit-android-lib (apply mk "miss.so" (src "lib3.c" "int f_other(void){return 1;}\n") page16) (assoc opts :exports #{"f_ok" "f_other"})) #"does not export")
                (expect-lib "a jbig2dec symbol" (audit-android-lib (apply mk "jbig.so" (src "lib4.c" "int f_ok(void){return 1;}\nint jbig2_ctx_new(void){return 2;}\n") page16) (assoc opts :exports nil)) #"excluded symbol")
                (expect-lib "libc++_shared.so as a dependency" (audit-android-lib (let [f (src "lib5.cpp" "#include <string>\nstd::string f_ok(void) { return std::string(\"x\"); }\n")] (apply sh! cxx "-shared" "-o" (str tmp "/shared.so") f page16) (str tmp "/shared.so")) (assoc opts :exports nil)) #"needs libc\+\+_shared\.so|C\+\+ runtime symbol")))
            (println "  SKIP --self-test: no Android NDK, the Android library audit was not exercised"))
          (if (and (= :mac (host-os)) (fs/which "xcrun"))
            (let [c1 (src "ios1.c" "int f_ok(void) { return 1; }\n")
                  mk (fn [out & flags] (apply sh! (concat ["xcrun" "--sdk" "iphoneos" "clang" "-arch" "arm64" "-miphoneos-version-min=13.0" "-dynamiclib" "-o" (str tmp "/" out) c1] flags)) (str tmp "/" out))
                  opts {:platform "IOS" :minos-max "13.0" :install-name "@rpath/libx.dylib" :exports #{"f_ok"}}
                  good (mk "good.dylib" "-install_name" "@rpath/libx.dylib")]
              (if (every? (comp #{:ok} first) (audit-ios-lib good opts))
                (println "  ok   an arm64 iOS dylib with the right install name and exports passes")
                (do (swap! fails inc) (println "  FAIL the clean iOS library does not pass:") (report! (audit-ios-lib good opts))))
              (expect-lib "an absolute install name" (audit-ios-lib (mk "abs.dylib" "-install_name" "/Users/x/libx.dylib") opts) #"install name")
              (expect-lib "the simulator platform where the device one is wanted" (audit-ios-lib (let [out (str tmp "/sim.dylib")] (sh! "xcrun" "--sdk" "iphonesimulator" "clang" "-arch" "arm64" "-mios-simulator-version-min=13.0" "-dynamiclib" "-install_name" "@rpath/libx.dylib" "-o" out c1) out) opts) #"platform")
              (expect-lib "a deployment target above the declared one" (audit-ios-lib (let [out (str tmp "/new.dylib")] (sh! "xcrun" "--sdk" "iphoneos" "clang" "-arch" "arm64" "-miphoneos-version-min=16.0" "-dynamiclib" "-install_name" "@rpath/libx.dylib" "-o" out c1) out) opts) #"minos")
              (expect-lib "an extra export" (audit-ios-lib (let [out (str tmp "/extra.dylib")] (sh! "xcrun" "--sdk" "iphoneos" "clang" "-arch" "arm64" "-miphoneos-version-min=13.0" "-dynamiclib" "-install_name" "@rpath/libx.dylib" "-o" out (src "ios2.c" "int f_ok(void){return 1;}\nint f_extra(void){return 2;}\n")) out) opts) #"exports what emon.h does not declare"))
            (println "  SKIP --self-test: no Xcode, the iOS library audit was not exercised")))
        (fs/delete-tree tmp)
        (if (zero? @fails) (println "  ok   --self-test: 16 planted violations, each named; the clean prefix passes (and the mobile library audit's planted violations, above)") (System/exit 1))))))

;; ------------------------------------------------------------------------------------------------ --smoke
(defn smoke! []
  (let [t triple prefix (prefix-of t) dir (str (build-root t) "/smoke")
        man (edn/read-string (slurp (str prefix "/manifest.edn")))
        cc (or (fs/which "cc") (fs/which "clang") (fs/which "gcc")) cxx (or (fs/which "c++") (fs/which "clang++") (fs/which "g++"))
        dyn (if (= :mac (:os (triple-cfg t))) ["otool" "-L"] ["ldd"])]
    (fs/create-dirs dir)
    (spit (str dir "/smoke.c")
          (str "#include <stdio.h>\nextern const char* TessVersion(void);\nextern char* getLeptonicaVersion(void);\n"
               "int main(void) { printf(\"tesseract %s | %s\\n\", TessVersion(), getLeptonicaVersion()); return 0; }\n"))
    (p/shell (str cc) "-c" (str dir "/smoke.c") "-o" (str dir "/smoke.o"))
    (apply p/shell (str cxx) "-o" (str dir "/smoke") (str dir "/smoke.o")
           (concat (map #(str prefix "/lib/lib" % ".a") (:link-order man)) (map #(str "-l" %) (remove #{"c++"} (:cxx-runtime man)))))
    (println "  ran:" (str/trim (:out (p/shell {:out :string} (str dir "/smoke")))))
    (let [deps (:out (apply p/shell {:out :string} (concat dyn [(str dir "/smoke")])))
          bad (filter #(re-find #"(?i)tesseract|lept|png|jpe?g|tiff|webp|gif|libz[.]" %) (str/split-lines deps))]
      (println "  dynamic dependencies of the linked program:")
      (doseq [l (str/split-lines deps)] (println "   " (str/trim l)))
      (if (seq bad)
        (die "a codec, Tesseract or Leptonica is linked dynamically: " (str/join "; " bad))
        (println "  ok   Tesseract, Leptonica and every codec are inside the program (static); only system libraries are loaded")))))

;; ------------------------------------------------------------------------------------------------ the build
(defn build! []
  (let [t triple cfg (triple-cfg t)
        _ (when-not (or (= t (host-triple)) (contains? (:cross-from cfg) (host-os)))
            (die t " cannot be built on this host (" (host-triple) "): native builds work on the host only (the mobile triples also cross-compile from " 
                 (str/join "/" (map name (:cross-from cfg))) "); .github/workflows/native.yml builds it on " (:runner cfg)))
        ndk (when (= :android (:os cfg)) (check-ndk!))
        _ (when (= :ios (:os cfg)) (when-not (fs/which "xcrun") (die "iOS triples need Xcode (xcrun)")))
        prefix (prefix-of t)
        jobs (min 4 (Integer/parseInt (or (opt "--jobs") "4")))
        t0 (System/currentTimeMillis)]
    (doseq [tool ["cmake" "tar" "curl"]] (when-not (fs/which tool) (die tool " is not on the PATH")))
    (if (and (not (flag? "--force")) (fs/exists? (str prefix "/.built")) (= (pin-hash) (str/trim (slurp (str prefix "/.built")))))
      (println "up to date:" prefix "(the pins, native.clj and giflib.CMakeLists.txt are unchanged; --force rebuilds)")
      (do
        (println "native" t "-> " prefix " (" (count (:sources pins)) "sources, -j" jobs ")")
        (doseq [s (:sources pins)] (extract! s))
        (doseq [d (:data pins)] (datafile d))
        ;; --from ID (a development aid, never CI): keep the prefix and rebuild from component ID on
        (let [from (opt "--from") todo (if from (drop-while #(not= from (:id %)) (:sources pins)) (:sources pins))]
          (when (and from (empty? todo)) (die "--from " from ": no such component"))
          (when-not from (fs/delete-tree prefix))
          (fs/create-dirs prefix)
          (doseq [s todo] (build-one! t s jobs)))
        (let [secs (/ (- (System/currentTimeMillis) t0) 1000.0)]
          (when (= :windows (:os cfg)) (rename-windows-libs! prefix))
          (write-manifest! t prefix secs ndk)
          (println (format "built in %.0f s; auditing" secs))
          (when-not (report! (audit t prefix (build-root t)))
            (fs/delete (str prefix "/manifest.edn"))
            (die "the audit failed; " prefix " is not to be used"))
          (spit (str prefix "/.built") (str (pin-hash) "\n")))))))

(defn- audit-desktop-exports [triple dir]
  (let [ext (case (:os (triple-cfg triple))
              :mac ".dylib"
              :linux ".so"
              (die "desktop export audit needs a macOS or Linux C bundle"))]
    (mapcat (fn [[file expected required?]]
              (let [path (str dir "/lib/" file ext)]
                (when (or required? (fs/exists? path))
                  (let [problems (exports/problems path expected)]
                    (if (seq problems) (map #(vector :fail %) problems)
                        [[:ok (str (fs/file-name path) ": exports exactly its ABI")]])))))
            [["libemon" (exports/header-functions) true]
             ["emon/adapters/libemon_ocr_tesseract" exports/adapter-abi false]
             ["emon/adapters/libemon_ocr_ppocr" exports/adapter-abi false]])))

(cond
  (flag? "--self-test") (self-test!)
  (flag? "--licenses") (licences! (flag? "--check"))
  (flag? "--check") (check!)
  (flag? "--fetch") (do (doseq [s (:sources pins)] (extract! s)) (doseq [d (:data pins)] (datafile d)) (println "ok: every source is downloaded and matches its pin"))
  (flag? "--pin-hash") (println (pin-hash))
  (flag? "--smoke") (smoke!)
  (flag? "--audit") (let [t triple]
                      (println "audit" t (prefix-of t))
                      (let [ok1 (report! (audit t (prefix-of t) (build-root t)))
                            mobile (mobile? (triple-cfg t))
                            version (:version (edn/read-string (slurp "version.edn")))
                            staged (str "dist/stage/c/archive/emon-c-" version "-" t)
                            lib-dir (or (opt "--lib-dir")
                                        (if mobile
                                          (abs (str ".cache/mobile/" t))
                                          (when (and (#{:linux :mac} (:os (triple-cfg t))) (fs/directory? staged))
                                            staged)))
                            lib (if mobile
                                  (audit-mobile-lib t lib-dir)
                                  (when lib-dir (audit-desktop-exports t lib-dir)))
                            _ (cond lib (println "audit the C bundle of" t lib-dir)
                                    mobile (println "  note" lib-dir "has no library (bb mobile --triple" t "): only the static dependencies were audited"))
                            ok2 (if lib (report! lib) true)]
                        (when-not (and ok1 ok2) (System/exit 1))))
  :else (build!))
