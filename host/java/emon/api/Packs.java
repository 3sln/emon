// THE PACKS, Java host (DEVLOG D928; the twin of `host/rust/src/packs.rs` and `host/go`'s: read the Rust file for the reasoning): the model files an adapter reads with, found, verified, handed over.
//
// WHAT IS KIN'S. Which packs exist, what each is for, their SHA-256 and sizes (`emon.Engines`' catalogue), which packs a conversion needs (`pkResolve`) and what to do about one that is
// missing (`emon.Adapters.adPackAction`: `never` and `EMON_OFFLINE=1` win over every hook; a hook fetches, provides, declines or substitutes). This file handles directories, files, hashes and
// the app's callbacks.
//
// NO HTTP IN THE LIBRARY (D913). A `fetch` decision goes to the app's own `Fetcher` (the host app supplies the download); with none it is `pack-fetch-unavailable:<id>` and the page is unread, never
// blank. EVERY pack is verified against the catalogue's SHA-256 and size before use, wherever it came from; a file that does not match is never used (one in the store is deleted).
//
// LAYOUT. The STORE is `<store>/<id>/<file>` and, for each engine, `<store>/.views/<engine>/<file>`: a flat directory of links to the verified files, which is what an adapter is given.
// Other directories (`addDir`, `$EMON_MODELS`) are searched read-only, as `<dir>/<id>/<file>` or `<dir>/<file>`.

package emon.api;

import emon.Engines;
import emon.Port;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import java.util.function.Predicate;

public final class Packs {
    /** The app's decisions about a pack (`PackDecision.action`). */
    public static final int FETCH = 1, PROVIDE = 2, DECLINE = 3, SUBSTITUTE = 4;
    /** The kinds of a pack event. */
    public static final int EVENT_START = 1, EVENT_PROGRESS = 2, EVENT_DONE = 3, EVENT_FAILED = 4, EVENT_CANCELLED = 5;

    /** One file of a requested pack (D933): its plain name, SHA-256 (lower-case hex), size and the known URLs in priority order (the default mirror, the GitHub `packs` release asset, then the app's mirrors). */
    public static final class PackFileRequest {
        public final String name, sha256;
        public final long bytes;
        public final List<String> urls;

        PackFileRequest(String name, String sha256, long bytes, List<String> urls) {
            this.name = name;
            this.sha256 = sha256;
            this.bytes = bytes;
            this.urls = List.copyOf(urls);
        }
    }

    /** What the library tells the hook about the pack it needs. */
    public static final class PackRequest {
        public final String pack, engine, kind, licence, reason, requestEngine;
        public final int rev;
        public final long bytes;
        /** Each file of the pack, with what an app needs to host and route it. */
        public final List<PackFileRequest> files;

        PackRequest(String pack, int rev, String engine, String kind, String licence, long bytes, String reason, String requestEngine, List<PackFileRequest> files) {
            this.files = files;
            this.pack = pack;
            this.rev = rev;
            this.engine = engine;
            this.kind = kind;
            this.licence = licence;
            this.bytes = bytes;
            this.reason = reason;
            this.requestEngine = requestEngine;
        }
    }

    /** What the hook answers: FETCH (the app's Fetcher), PROVIDE (data, or path: a file, or a directory holding the pack's files), DECLINE or SUBSTITUTE (engine: another implementation of the same OIL engine). */
    public static final class PackDecision {
        public int action;
        public byte[] data;
        public String path, engine;

        public static PackDecision fetch() {
            return of(FETCH);
        }

        public static PackDecision decline() {
            return of(DECLINE);
        }

        public static PackDecision provideBytes(byte[] data) {
            PackDecision d = of(PROVIDE);
            d.data = data;
            return d;
        }

        public static PackDecision providePath(String path) {
            PackDecision d = of(PROVIDE);
            d.path = path;
            return d;
        }

        public static PackDecision substitute(String engine) {
            PackDecision d = of(SUBSTITUTE);
            d.engine = engine;
            return d;
        }

        private static PackDecision of(int a) {
            PackDecision d = new PackDecision();
            d.action = a;
            return d;
        }
    }

    /** One step of a pack's download (`packs.events`): library-initiated (byApp false) or the app's own `ensure`. */
    public static final class PackEvent {
        public final int kind;
        public final String pack, engine, message;
        public final long done, total;
        public final boolean byApp;

        PackEvent(int kind, String pack, String engine, long done, long total, boolean byApp, String message) {
            this.kind = kind;
            this.pack = pack;
            this.engine = engine;
            this.done = done;
            this.total = total;
            this.byApp = byApp;
            this.message = message;
        }
    }

    // ---------------------------------------------------------------------------------------------- the status of each pack (D933)
    //
    // What an app's UI shows while packs load: a pack is missing, queued, downloading (bytes done of total, from which mirror), verifying, ready (at its revision) or failed (why, and whether the
    // next request tries again). It follows the places the pack events come from, so a download the library starts, one the app starts with `ensure`, and bytes or a path the app provides
    // (verifying, then ready or failed) all show. `status()` and `status(id)` are snapshots, `addStatusListener` the subscription, `summary()` the aggregate; `OcrEngines.engineReady(name)` the "OCR ready" signal.

    /** Where a pack is. */
    public enum State {
        MISSING, QUEUED, DOWNLOADING, VERIFYING, READY, FAILED;

        public String text() {
            return name().toLowerCase();
        }
    }

    /** The state of one pack, with its id, revision and engine. */
    public static final class PackStatus {
        public final String id, engine, mirror, reason;
        public final int rev;
        public final State state;
        /** Bytes of the whole pack. */
        public final long done, total;
        /** Failed, and the next request that needs the pack tries again (a download that failed on the network; not a hash mismatch, a cancel or a refused provide). */
        public final boolean willRetry, byApp;

        PackStatus(PackInfo i, State state, long done, long total, boolean byApp, String mirror, String reason, boolean willRetry) {
            this.id = i.id;
            this.rev = i.rev;
            this.engine = i.engineName;
            this.state = state;
            this.done = done;
            this.total = total;
            this.byApp = byApp;
            this.mirror = mirror;
            this.reason = reason;
            this.willRetry = willRetry;
        }
    }

    /** What a simple UI reads: is anything loading, how many downloads, how far along (bytes of the packs in flight). */
    public static final class PackSummary {
        public final boolean busy;
        public final int activeDownloads, queued;
        public final long done, total;

        PackSummary(boolean busy, int activeDownloads, int queued, long done, long total) {
            this.busy = busy;
            this.activeDownloads = activeDownloads;
            this.queued = queued;
            this.done = done;
            this.total = total;
        }

        /** 0 to 1 (1 when nothing is in flight). */
        public double progress() {
            return total == 0 ? 1.0 : (double) done / total;
        }
    }

    private final Map<Integer, PackStatus> statuses = new HashMap<>();
    private final List<java.util.function.Consumer<PackStatus>> statusListeners = new java.util.concurrent.CopyOnWriteArrayList<>();

    /** Listens to every state change of any pack, on the thread that changed it. */
    public void addStatusListener(java.util.function.Consumer<PackStatus> f) {
        statusListeners.add(f);
    }

    public void removeStatusListener(java.util.function.Consumer<PackStatus> f) {
        statusListeners.remove(f);
    }

    private void setStatus(PackInfo info, State state, long done, long total, boolean app, String mirror, String reason, boolean retry) {
        PackStatus st = new PackStatus(info, state, done, total, app, mirror, reason, retry);
        synchronized (mu) {
            if (state == State.READY) {
                statuses.remove(info.code);
            } else {
                statuses.put(info.code, st);
            }
        }
        for (java.util.function.Consumer<PackStatus> l : statusListeners) {
            l.accept(st);
        }
    }

    /** Records the URL a pack is being downloaded from (the default downloader tells it for each URL it tries). */
    void noteMirror(String pack, String url) {
        PackInfo info = packInfo(packFind(pack));
        PackStatus cur;
        synchronized (mu) {
            cur = statuses.get(info.code);
        }
        if (cur != null && cur.state == State.DOWNLOADING) {
            setStatus(info, State.DOWNLOADING, cur.done, cur.total, cur.byApp, url, "", false);
        }
    }

    private String currentMirror(PackInfo info) {
        synchronized (mu) {
            PackStatus cur = statuses.get(info.code);
            return cur == null ? "" : cur.mirror;
        }
    }

    /** The state of every pack: what is in flight or failed as recorded, else ready (here and verified) or missing. */
    public List<PackStatus> status() {
        List<PackStatus> out = new ArrayList<>();
        for (int c = 1; c <= packCount(); c++) {
            out.add(statusOf(c));
        }
        return out;
    }

    /** The state of one pack by id. */
    public PackStatus status(String id) {
        int c = packFind(id);
        if (c < 0) {
            throw new IllegalArgumentException("unknown pack: " + id);
        }
        return statusOf(c);
    }

    private PackStatus statusOf(int c) {
        synchronized (mu) {
            PackStatus st = statuses.get(c);
            if (st != null) {
                return st;
            }
        }
        PackInfo info = packInfo(c);
        boolean ready = locate(c) != null;
        return new PackStatus(info, ready ? State.READY : State.MISSING, ready ? info.bytes : 0, info.bytes, false, "", "", false);
    }

    /** The aggregate over the packs in flight. */
    public PackSummary summary() {
        int active = 0, queued = 0;
        long done = 0, total = 0;
        boolean busy = false;
        synchronized (mu) {
            for (PackStatus st : statuses.values()) {
                if (st.state == State.DOWNLOADING) {
                    active++;
                } else if (st.state == State.QUEUED) {
                    queued++;
                } else if (st.state != State.VERIFYING) {
                    continue;
                }
                busy = true;
                done += st.done;
                total += st.total;
            }
        }
        return new PackSummary(busy, active, queued, done, total);
    }

    /** The app's download: the bytes of one file of a pack. Report bytes received through progress (it answers true to stop); throw to fail. */
    public interface Fetcher {
        byte[] fetch(String pack, String file, long bytes, java.util.function.LongPredicate progress) throws Exception;
    }

    static final class PackFile {
        final String name;
        final long bytes;
        final byte[] sha;

        PackFile(String name, long bytes, byte[] sha) {
            this.name = name;
            this.bytes = bytes;
            this.sha = sha;
        }

        boolean matches(byte[] data) {
            return data.length == bytes && Arrays.equals(sha256(data), sha);
        }
    }

    static final class PackInfo {
        int code, rev, engine, kind;
        String id, engineName, kindName, licence;
        long bytes;
        List<PackFile> files = new ArrayList<>();
    }

    /** One row of `pk-resolve`'s answer. */
    static final class Row {
        int state, engine, pack, lang;
    }

    /** What becomes of a pack a request needs. */
    static final class Need {
        static final int READY = 0, UNREAD = 1, SUBSTITUTE = 2;
        final int kind;
        final String text;

        Need(int kind, String text) {
            this.kind = kind;
            this.text = text;
        }
    }

    // ---------------------------------------------------------------------------------------------- where a pack file can be downloaded (D933)
    //
    // ONE DEFINITION for every host (release/packs/hosting.edn; `bb packs-hosting` checks it). The content-addressed mirror serves `<base>/sha256/<hex>`; the append-only `packs` GitHub release is
    // the fallback and where to download by hand to host the files yourself. The app's mirrors come after (or replace them): a base URL or a template with `{sha}`, `{id}`, `{rev}`, `{file}`.

    public static final String MIRROR_R2 = "https://emon-packs.3sln.com";
    public static final String MIRROR_GITHUB = "https://github.com/3sln/emon/releases/download/packs/{id}@{rev}-{file}";

    /** A mirror list as text: separated by commas or line breaks, empty items dropped. */
    public static List<String> parseMirrors(String text) {
        List<String> out = new ArrayList<>();
        if (text != null) {
            for (String m : text.split("[,\\r\\n]")) {
                if (!m.trim().isEmpty()) {
                    out.add(m.trim());
                }
            }
        }
        return out;
    }

    /** The URL of a file under one mirror. */
    public static String mirrorUrl(String mirror, String id, int rev, String file, String shaHex) {
        if (mirror.contains("{")) {
            return mirror.replace("{sha}", shaHex).replace("{id}", id).replace("{rev}", Integer.toString(rev)).replace("{file}", file);
        }
        String base = mirror;
        while (base.endsWith("/")) {
            base = base.substring(0, base.length() - 1);
        }
        return base + "/sha256/" + shaHex;
    }

    /** The known URLs of a file, best first: the default mirrors (R2, then the GitHub asset), then the app's, or only the app's when `replace` and it has any. */
    public static List<String> fileUrls(String id, int rev, String file, String shaHex, List<String> app, boolean replace) {
        List<String> list = new ArrayList<>();
        if (!(replace && !app.isEmpty())) {
            list.add(MIRROR_R2);
            list.add(MIRROR_GITHUB);
        }
        list.addAll(app);
        List<String> out = new ArrayList<>();
        for (String m : list) {
            String u = mirrorUrl(m, id, rev, file, shaHex);
            if (!out.contains(u)) {
                out.add(u);
            }
        }
        return out;
    }

    static String storeDir(String id, int rev) {
        return id + "@" + rev;
    }

    /** Deletes the store's directories of revisions of `id` older than `rev`. Called only after `rev` is whole and verified; a newer revision (another library version's) and everything not `<id>@<number>` stays. */
    static void pruneOlderRevs(Path store, String id, int rev) {
        try (java.util.stream.Stream<Path> dirs = Files.list(store)) {
            for (Path d : (Iterable<Path>) dirs::iterator) {
                String n = d.getFileName().toString();
                if (!n.startsWith(id + "@")) {
                    continue;
                }
                try {
                    if (Integer.parseInt(n.substring(id.length() + 1)) < rev) {
                        deleteTree(d);
                    }
                } catch (NumberFormatException e) {
                    // not a revision directory
                }
            }
        } catch (IOException e) {
            // no store yet
        }
    }

    private static void deleteTree(Path d) throws IOException {
        try (java.util.stream.Stream<Path> w = Files.walk(d)) {
            for (Path x : (Iterable<Path>) w.sorted(java.util.Comparator.reverseOrder())::iterator) {
                Files.deleteIfExists(x);
            }
        }
    }

    // ---------------------------------------------------------------------------------------------- the catalogue, as kin holds it

    static int packCount() {
        return Engines.pkPackCount();
    }

    static String engName(int eng) {
        StringBuilder s = new StringBuilder();
        Engines.engEmitName(s, eng);
        return s.toString();
    }

    static int engFind(String name) {
        byte[] b = name.getBytes(java.nio.charset.StandardCharsets.UTF_8);
        return Engines.engFind(b, 0, b.length);
    }

    static int packFind(String name) {
        for (int p = 1; p <= packCount(); p++) {
            if (packInfo(p).id.equals(name)) {
                return p;
            }
        }
        return -1;
    }

    static PackInfo packInfo(int p) {
        PackInfo info = new PackInfo();
        info.code = p;
        StringBuilder id = new StringBuilder();
        emon.Packdata.pkidEmitName(id, p);
        info.id = id.toString();
        info.rev = Engines.pkPackRev(p);
        info.engine = Engines.pkPackEngine(p);
        info.engineName = info.engine != 0 ? engName(info.engine) : "any";
        info.kind = Engines.pkPackKind(p);
        StringBuilder k = new StringBuilder();
        Engines.pkindEmitName(k, info.kind);
        info.kindName = k.toString();
        StringBuilder l = new StringBuilder();
        emon.Packdata.plicEmitName(l, Engines.pkPackLicence(p));
        info.licence = l.toString();
        info.bytes = Engines.pkPackBytes(p) & 0xffffffffL;
        for (int i = 0; i < Engines.pkPackFileCount(p); i++) {
            StringBuilder name = new StringBuilder();
            Engines.pkPackFileName(p, i, name);
            byte[] sha = new byte[32];
            for (int w = 0; w < 8; w++) {
                int v = Engines.pkPackFileSha(p, i, w);
                sha[4 * w] = (byte) (v >>> 24);
                sha[4 * w + 1] = (byte) (v >>> 16);
                sha[4 * w + 2] = (byte) (v >>> 8);
                sha[4 * w + 3] = (byte) v;
            }
            info.files.add(new PackFile(name.toString(), Engines.pkPackFileBytes(p, i) & 0xffffffffL, sha));
        }
        return info;
    }

    static byte[] sha256(byte[] data) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(data);
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    static byte[] hashFile(Path path) throws IOException {
        try (InputStream in = Files.newInputStream(path)) {
            MessageDigest h = MessageDigest.getInstance("SHA-256");
            byte[] buf = new byte[1 << 20];
            int n;
            while ((n = in.read(buf)) > 0) {
                h.update(buf, 0, n);
            }
            return h.digest();
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    static int platformClass() {
        String os = System.getProperty("os.name", "").toLowerCase();
        return os.contains("mac") ? Engines.pclsMacos() : os.contains("win") ? Engines.pclsWindows() : Engines.pclsLinux();
    }

    private static String env(String k) {
        String v = System.getenv(k);
        return v == null || v.isEmpty() ? null : v;
    }

    /** The store when nobody names one: `$EMON_PACK_CACHE`, else the user's cache directory. */
    public static Path defaultStore() {
        String d = env("EMON_PACK_CACHE");
        if (d != null) {
            return Path.of(d);
        }
        String home = env("HOME");
        String os = System.getProperty("os.name", "").toLowerCase();
        Path p = null;
        if (os.contains("mac")) {
            p = home == null ? null : Path.of(home, "Library/Caches/emon/packs");
        } else if (os.contains("win")) {
            p = env("LOCALAPPDATA") == null ? null : Path.of(env("LOCALAPPDATA"), "emon", "packs");
        } else if (env("XDG_CACHE_HOME") != null) {
            p = Path.of(env("XDG_CACHE_HOME"), "emon/packs");
        } else if (home != null) {
            p = Path.of(home, ".cache/emon/packs");
        }
        if (p != null) {
            try {
                Files.createDirectories(p);
                return p;
            } catch (IOException e) {
                // not a store: the temporary directory is
            }
        }
        return Path.of(System.getProperty("java.io.tmpdir"), "emon-packs");
    }

    /** `EMON_OFFLINE=1`: nothing is fetched and no hook is asked, whatever the mode says. */
    public static boolean offline() {
        return "1".equals(env("EMON_OFFLINE"));
    }

    // ---------------------------------------------------------------------------------------------- state

    private final Object mu = new Object();
    private Path store = defaultStore();
    private final List<Path> extra = new ArrayList<>();
    private int mode = Engines.pfetchNever();
    private Function<PackRequest, PackDecision> hook;
    private Predicate<PackEvent> events;
    private volatile boolean cancel;
    private final Map<Path, long[]> good = new HashMap<>();
    private final List<String> notes = new ArrayList<>();
    private Fetcher fetcher;
    // the app's mirrors, and whether they replace the default ones (`$EMON_PACKS_URL` is a list that replaces)
    private List<String> mirrors = parseMirrors(env("EMON_PACKS_URL"));
    private boolean replaceMirrors = true;
    private final Object fetchLock = new Object();
    private final int cls = platformClass();

    Packs() {
    }

    int platform() {
        return cls;
    }

    /** The directory the library owns (`<store>/<id>/<file>`). */
    public Path store() {
        synchronized (mu) {
            return store;
        }
    }

    /** Names the store (made if need be). */
    public void setStore(Path dir) {
        try {
            Files.createDirectories(dir);
        } catch (IOException e) {
            throw new emon.ffi.Unavailable("pack-dir-missing: the pack directory " + dir + " cannot be made: " + e.getMessage());
        }
        synchronized (mu) {
            store = dir;
        }
    }

    /** A directory that is searched, read-only, for packs (`<dir>/<id>/<file>` or `<dir>/<file>`). */
    public void addDir(Path dir) {
        synchronized (mu) {
            if (!extra.contains(dir)) {
                extra.add(dir);
            }
        }
    }

    /** How packs come: `never` (what is here), `cache` (what is cached is used) or `auto` (fetch on demand through the Fetcher or the hook). */
    public enum Mode {
        NEVER, CACHE, AUTO;

        int code() {
            return this == NEVER ? Engines.pfetchNever() : this == CACHE ? Engines.pfetchCache() : Engines.pfetchAuto();
        }
    }

    public void setMode(Mode m) {
        synchronized (mu) {
            mode = m.code();
        }
    }

    int mode() {
        synchronized (mu) {
            return mode;
        }
    }

    /** The app's hook for a pack a conversion needs and is not here (D896). Null removes it. */
    public void onPackNeeded(Function<PackRequest, PackDecision> f) {
        synchronized (mu) {
            hook = f;
        }
    }

    /** The one progress and cancel stream (`packs.events`); answering true cancels the running fetch. Null removes it. */
    public void onPackEvent(Predicate<PackEvent> f) {
        synchronized (mu) {
            events = f;
        }
    }

    /** The app's download (the library has no HTTP client, D913). */
    public void setFetcher(Fetcher f) {
        synchronized (mu) {
            fetcher = f;
        }
    }

    /** The app's own pack mirrors, each a base URL (`<base>/sha256/<hex>`) or a template with `{sha}`, `{id}`, `{rev}`, `{file}`: after the default ones (R2, then the GitHub release) or, with `replace`, instead of them. */
    public void setMirrors(List<String> mirrors, boolean replace) {
        synchronized (mu) {
            this.mirrors = List.copyOf(mirrors);
            this.replaceMirrors = replace;
        }
    }

    /** The known URLs of one file of a pack (kin's pack id, the file's name), best first: what a hook is given and what the default downloader tries in order. */
    public List<String> urls(String pack, String file) {
        PackInfo info = packInfo(packFind(pack));
        for (PackFile f : info.files) {
            if (f.name.equals(file)) {
                return urls(info, f);
            }
        }
        throw new IllegalArgumentException("unknown pack file: " + pack + "/" + file);
    }

    /** The SHA-256 the catalogue pins for a file of a pack. */
    byte[] pinnedSha(String pack, String file) {
        for (PackFile f : packInfo(packFind(pack)).files) {
            if (f.name.equals(file)) {
                return f.sha;
            }
        }
        throw new IllegalArgumentException("unknown pack file: " + pack + "/" + file);
    }

    List<String> urls(PackInfo info, PackFile f) {
        List<String> app;
        boolean replace;
        synchronized (mu) {
            app = mirrors;
            replace = replaceMirrors;
        }
        return fileUrls(info.id, info.rev, f.name, hex(f.sha), app, replace);
    }

    static String hex(byte[] b) {
        StringBuilder s = new StringBuilder();
        for (byte x : b) {
            s.append(String.format("%02x", x & 0xff));
        }
        return s.toString();
    }

    /** Asks the running fetch to stop (any thread): the pack is then missing, `pack-fetch-cancelled:<id>`. */
    public void cancel() {
        cancel = true;
    }

    private boolean hasHook() {
        synchronized (mu) {
            return hook != null;
        }
    }

    /** What happened to packs since the last call: mismatches, failed fetches. */
    public List<String> takeNotes() {
        synchronized (mu) {
            List<String> n = new ArrayList<>(notes);
            notes.clear();
            return n;
        }
    }

    private void note(String s) {
        synchronized (mu) {
            notes.add(s);
        }
    }

    // ---------------------------------------------------------------------------------------------- finding and verifying

    private List<Object[]> candidates(PackInfo info, PackFile f) {
        List<Object[]> v = new ArrayList<>();
        // the store keeps each revision in a directory of its own (`<id>@<rev>`: what the library wrote) and still reads `<id>` (what an app placed by hand)
        v.add(new Object[] {store().resolve(storeDir(info.id, info.rev)).resolve(f.name), true});
        v.add(new Object[] {store().resolve(info.id).resolve(f.name), false});
        List<Path> dirs;
        synchronized (mu) {
            dirs = new ArrayList<>(extra);
        }
        String m = env("EMON_MODELS");
        if (m != null) {
            for (String d : m.split(java.io.File.pathSeparator)) {
                if (!d.isEmpty()) {
                    dirs.add(Path.of(d));
                }
            }
        }
        for (Path d : dirs) {
            v.add(new Object[] {d.resolve(info.id).resolve(f.name), false});
            v.add(new Object[] {d.resolve(f.name), false});
        }
        return v;
    }

    private boolean verify(Path path, PackFile f) {
        long len, mt;
        try {
            if (!Files.isRegularFile(path)) {
                return false;
            }
            len = Files.size(path);
            mt = Files.getLastModifiedTime(path).toMillis();
        } catch (IOException e) {
            return false;
        }
        if (len != f.bytes) {
            return false;
        }
        synchronized (mu) {
            long[] s = good.get(path);
            if (s != null && s[0] == len && s[1] == mt) {
                return true;
            }
        }
        try {
            if (Arrays.equals(hashFile(path), f.sha)) {
                synchronized (mu) {
                    good.put(path, new long[] {len, mt});
                }
                return true;
            }
        } catch (IOException e) {
            // unreadable: not verified
        }
        return false;
    }

    /** The verified files of pack `p` (one per file, in the catalogue's order), or null when any is absent or does not match. */
    List<Path> locate(int p) {
        PackInfo info = packInfo(p);
        List<Path> out = new ArrayList<>();
        for (PackFile f : info.files) {
            Path found = null;
            for (Object[] c : candidates(info, f)) {
                Path path = (Path) c[0];
                if (!Files.exists(path)) {
                    continue;
                }
                if (verify(path, f)) {
                    found = path;
                    break;
                }
                note("pack-hash-mismatch:" + info.id);
                if ((Boolean) c[1]) {
                    try {
                        Files.deleteIfExists(path);
                    } catch (IOException e) {
                        // left
                    }
                }
            }
            if (found == null) {
                return null;
            }
            out.add(found);
        }
        return out;
    }

    List<Integer> installed() {
        List<Integer> v = new ArrayList<>();
        for (int p = 1; p <= packCount(); p++) {
            if (locate(p) != null) {
                v.add(p);
            }
        }
        return v;
    }

    /** The flat directory an adapter of `engine` (kin's engine name) reads: links to the verified files of the packs it reads, rebuilt each time. */
    Path view(String engine) {
        Path dir = store().resolve(".views").resolve(engine);
        try {
            Files.createDirectories(dir);
        } catch (IOException e) {
            throw new emon.ffi.Unavailable("pack-dir-missing: " + dir + ": " + e.getMessage());
        }
        int eng = Math.max(engFind(engine), 0);
        int lexicon = engine.equals("ppocr") ? packFind("tess-fast-eng") : -1;
        Map<String, Path> want = new HashMap<>();
        for (int p = 1; p <= packCount(); p++) {
            int pe = Engines.pkPackEngine(p);
            if (pe != 0 && pe != eng && lexicon != p) {
                continue;
            }
            List<Path> paths = locate(p);
            if (paths != null) {
                PackInfo info = packInfo(p);
                for (int i = 0; i < info.files.size(); i++) {
                    want.put(info.files.get(i).name, paths.get(i));
                }
            }
        }
        try (var rd = Files.list(dir)) {
            for (Path e : rd.toList()) {
                if (!want.containsKey(e.getFileName().toString())) {
                    Files.deleteIfExists(e);
                }
            }
        } catch (IOException e) {
            // left
        }
        for (Map.Entry<String, Path> w : want.entrySet()) {
            Path dst = dir.resolve(w.getKey()), src = w.getValue();
            try {
                boolean same = Files.exists(dst) && Files.size(dst) == Files.size(src) && Files.getLastModifiedTime(dst).equals(Files.getLastModifiedTime(src));
                if (!same) {
                    Files.deleteIfExists(dst);
                    try {
                        Files.createLink(dst, src);
                    } catch (IOException | UnsupportedOperationException e) {
                        Files.copy(src, dst, StandardCopyOption.COPY_ATTRIBUTES);
                    }
                }
            } catch (IOException e) {
                throw new emon.ffi.Unavailable("pack-dir-missing: " + dst + ": " + e.getMessage());
            }
        }
        return dir;
    }

    // ---------------------------------------------------------------------------------------------- what a conversion needs

    List<Row> resolve(List<Integer> engines, List<Integer> langs, boolean osd) {
        return resolveWith(engines, langs, osd, installed());
    }

    List<Row> resolveWith(List<Integer> engines, List<Integer> langs, boolean osd, List<Integer> installed) {
        Port.Cells l = Port.newCells(), e = Port.newCells(), i = Port.newCells(), out = Port.newCells(), scratch = Port.newCells();
        langs.forEach(v -> Port.cellsPush(l, v));
        engines.forEach(v -> Port.cellsPush(e, v));
        installed.forEach(v -> Port.cellsPush(i, v));
        int r = Engines.pkResolve(cls, osd ? Engines.pkfOsd() : 0, l, e, i, out, scratch);
        if (r != 0) {
            StringBuilder msg = new StringBuilder();
            Engines.pkExplain(r, out, msg);
            throw new IllegalStateException(msg.toString());
        }
        return rows(out);
    }

    static List<Row> rows(Port.Cells out) {
        List<Row> v = new ArrayList<>();
        for (int k = 0; k < Engines.pkRows(out); k++) {
            Row r = new Row();
            r.state = Engines.pkRowState(out, k);
            r.engine = Engines.pkRowEngine(out, k);
            r.pack = Engines.pkRowPack(out, k);
            r.lang = Engines.pkRowLang(out, k);
            v.add(r);
        }
        return v;
    }

    // ---------------------------------------------------------------------------------------------- the hook, events

    private boolean emit(int kind, PackInfo info, long done, long total, boolean app, String message) {
        Predicate<PackEvent> ev;
        synchronized (mu) {
            ev = events;
        }
        String mirror = currentMirror(info);
        switch (kind) {
            case EVENT_START, EVENT_PROGRESS -> setStatus(info, State.DOWNLOADING, done, total, app, mirror, "", false);
            case EVENT_DONE -> setStatus(info, State.READY, total, total, app, "", "", false);
            case EVENT_FAILED -> setStatus(info, State.FAILED, done, total, app, "", message, !message.contains("pack-hash-mismatch") && !message.contains("pack-provide-failed"));
            case EVENT_CANCELLED -> setStatus(info, State.FAILED, done, total, app, "", "pack-fetch-cancelled:" + info.id, false);
            default -> {
            }
        }
        boolean stop = false;
        if (ev != null) {
            stop = ev.test(new PackEvent(kind, info.id, info.engineName, done, total, app, message));
        }
        return stop || cancel;
    }

    private PackDecision ask(PackInfo info, String reason, String requestEngine) {
        Function<PackRequest, PackDecision> h;
        synchronized (mu) {
            h = hook;
        }
        if (h == null) {
            return new PackDecision();
        }
        PackDecision d;
        try {
            List<PackFileRequest> files = new ArrayList<>();
            for (PackFile f : info.files) {
                files.add(new PackFileRequest(f.name, hex(f.sha), f.bytes, urls(info, f)));
            }
            d = h.apply(new PackRequest(info.id, info.rev, info.engineName, info.kindName, info.licence, info.bytes, reason, requestEngine, files));
        } catch (RuntimeException e) {
            return new PackDecision();
        }
        return d == null ? new PackDecision() : d;
    }

    // ---------------------------------------------------------------------------------------------- a pack a request needs

    /** D896: what becomes of pack `p`, which a conversion needs. Kin decides what to do (`ad-pack-action`); this does it. */
    Need need(int p, String reason, String requestEngine) {
        PackInfo info = packInfo(p);
        int present = locate(p) != null ? 1 : 0;
        int md = mode(), off = offline() ? 1 : 0, hk = hasHook() ? 1 : 0;
        boolean asks = emon.Adapters.adAsksHook(present, md, off, hk) == 1;
        PackDecision decision = asks ? ask(info, reason, requestEngine) : new PackDecision();
        int action = emon.Adapters.adPackAction(present, md, off, hk, decision.action);
        if (action == emon.Adapters.pactUse()) {
            return new Need(Need.READY, "");
        } else if (action == emon.Adapters.pactFetch()) {
            try {
                fetch(info, false);
                return new Need(Need.READY, "");
            } catch (PackError e) {
                return new Need(Need.UNREAD, e.getMessage());
            }
        } else if (action == emon.Adapters.pactProvided()) {
            try {
                install(info, decision);
                return new Need(Need.READY, "");
            } catch (PackError e) {
                return new Need(Need.UNREAD, e.getMessage());
            }
        } else if (action == emon.Adapters.pactSubstitute()) {
            return new Need(Need.SUBSTITUTE, decision.engine == null ? "" : decision.engine);
        } else if (asks && decision.action == FETCH && !hasFetcher()) {
            String error = "pack-fetch-unavailable:" + info.id;
            note(error);
            return new Need(Need.UNREAD, error);
        }
        return new Need(Need.UNREAD, "pack-missing:" + info.id);
    }

    boolean hasFetcherPublic() {
        return hasFetcher();
    }

    private boolean hasFetcher() {
        synchronized (mu) {
            return fetcher != null;
        }
    }

    static final class PackError extends Exception {
        private static final long serialVersionUID = 1L;

        PackError(String m) {
            super(m, null, false, false);
        }
    }

    private void install(PackInfo info, PackDecision d) throws PackError {
        setStatus(info, State.VERIFYING, info.bytes, info.bytes, true, "", "", false);
        try {
            installFiles(info, d);
        } catch (PackError e) {
            setStatus(info, State.FAILED, 0, info.bytes, true, "", e.getMessage(), false);
            throw e;
        }
        setStatus(info, State.READY, info.bytes, info.bytes, true, "", "", false);
    }

    private void installFiles(PackInfo info, PackDecision d) throws PackError {
        String id = info.id;
        List<byte[]> staged = new ArrayList<>();
        for (PackFile f : info.files) {
            byte[] bytes;
            if (d.data != null && d.data.length > 0) {
                if (info.files.size() != 1) {
                    throw new PackError("pack-provide-failed:" + id);
                }
                bytes = d.data.clone();
            } else if (d.path != null && !d.path.isEmpty()) {
                Path path = Path.of(d.path);
                Path file = Files.isDirectory(path) ? path.resolve(f.name) : path;
                try {
                    bytes = Files.readAllBytes(file);
                } catch (IOException e) {
                    throw new PackError("pack-provide-failed:" + id);
                }
            } else {
                throw new PackError("pack-provide-failed:" + id);
            }
            if (!f.matches(bytes)) {
                note("pack-hash-mismatch:" + id);
                throw new PackError("pack-hash-mismatch:" + id);
            }
            staged.add(bytes);
        }
        try {
            keep(info, staged);
        } catch (IOException | PackError e) {
            throw new PackError("pack-provide-failed:" + id);
        }
    }

    private void keep(PackInfo info, List<byte[]> staged) throws IOException, PackError {
        Path dir = store().resolve(storeDir(info.id, info.rev));
        Files.createDirectories(dir);
        for (int i = 0; i < staged.size(); i++) {
            Path dst = dir.resolve(info.files.get(i).name);
            Path tmp = dir.resolve(info.files.get(i).name + ".part" + ProcessHandle.current().pid());
            try {
                Files.write(tmp, staged.get(i));
                Files.move(tmp, dst, StandardCopyOption.REPLACE_EXISTING);
            } finally {
                Files.deleteIfExists(tmp);
            }
        }
        if (locate(info.code) == null) {
            throw new PackError("installed files could not be verified");
        }
        // this revision is whole and verified: only now do the older ones go (a failed or partial download never reaches here)
        pruneOlderRevs(store(), info.id, info.rev);
    }

    /** The packs of `ids` (kin's pack ids), fetched now (the app's `packs.ensure`): progress and cancel through the events. Only when the mode lets anything be fetched; the bytes come from the Fetcher. */
    public void ensure(String... ids) {
        if (offline()) {
            throw new emon.ffi.Unavailable("EMON_OFFLINE=1: nothing is fetched");
        }
        if (mode() != Engines.pfetchAuto()) {
            throw new emon.ffi.Unavailable("the pack mode does not fetch (it is `never` or `cache`)");
        }
        // everything that is missing is queued now, so a UI shows the whole job
        for (String id : ids) {
            int p = packFind(id);
            if (p >= 0 && locate(p) == null) {
                PackInfo info = packInfo(p);
                setStatus(info, State.QUEUED, 0, info.bytes, true, "", "", false);
            }
        }
        for (String id : ids) {
            int p = packFind(id);
            if (p < 0) {
                throw new IllegalArgumentException("unknown pack: " + id);
            }
            if (locate(p) != null) {
                continue;
            }
            try {
                fetch(packInfo(p), true);
            } catch (PackError e) {
                throw new emon.ffi.Unavailable(e.getMessage());
            }
        }
    }

    private void fetch(PackInfo info, boolean app) throws PackError {
        setStatus(info, State.QUEUED, 0, info.bytes, app, "", "", false);
        synchronized (fetchLock) {
            if (locate(info.code) != null) {
                synchronized (mu) {
                    statuses.remove(info.code);
                }
                return;
            }
            String id = info.id;
            Fetcher fx;
            synchronized (mu) {
                fx = fetcher;
            }
            if (fx == null) {
                String error = "pack-fetch-unavailable:" + id;
                note(error);
                setStatus(info, State.FAILED, 0, info.bytes, app, "", error, false);
                throw new PackError(error);
            }
            cancel = false;
            emit(EVENT_START, info, 0, info.bytes, app, "");
            long base = 0;
            List<byte[]> staged = new ArrayList<>();
            for (PackFile f : info.files) {
                boolean[] cancelled = {cancel};
                long[] received = {0};
                final long b = base;
                byte[] bytes = null;
                Exception failure = null;
                try {
                    bytes = fx.fetch(id, f.name, f.bytes, done -> {
                        done = Math.min(done, f.bytes);
                        if (done > received[0]) {
                            received[0] = done;
                            cancelled[0] |= emit(EVENT_PROGRESS, info, b + done, info.bytes, app, "");
                        }
                        cancelled[0] |= cancel;
                        return cancelled[0];
                    });
                } catch (Exception e) {
                    failure = e;
                }
                if (cancelled[0] || cancel) {
                    emit(EVENT_CANCELLED, info, base, info.bytes, app, "");
                    String error = "pack-fetch-cancelled:" + id;
                    note(error);
                    throw new PackError(error);
                }
                if (failure != null || bytes == null) {
                    String error = "pack-fetch-failed:" + id + ": " + (failure == null ? "no bytes" : String.valueOf(failure.getMessage()));
                    note(error);
                    emit(EVENT_FAILED, info, base, info.bytes, app, error);
                    throw new PackError(error);
                }
                setStatus(info, State.VERIFYING, base + f.bytes, info.bytes, app, "", "", false);
                if (!f.matches(bytes)) {
                    String error = "pack-hash-mismatch:" + id;
                    note(error);
                    emit(EVENT_FAILED, info, base, info.bytes, app, error);
                    throw new PackError(error);
                }
                staged.add(bytes);
                base += f.bytes;
            }
            try {
                keep(info, staged);
            } catch (IOException | PackError e) {
                String error = "pack-fetch-failed:" + id + ": " + e.getMessage();
                note(error);
                emit(EVENT_FAILED, info, base, info.bytes, app, error);
                throw new PackError(error);
            }
            emit(EVENT_DONE, info, info.bytes, info.bytes, app, "");
        }
    }
}
