// The Engine API's native tests, Java (DEVLOG P9.1), run by `bb slice` (`kin/scripts/slice`) against the assembled tree
// (`kin/scripts/emon-java-build`): the twin of `host/go/engine_test.go` and `host/rust/tests/engine.rs`, test for test (this
// machine has a JDK and no JUnit, D044: a plain runner). They read fixtures from the repository's `test/`: a TEST may read
// files, the library may not (D058). `EMON_ROOT` is the repository root (default: the working directory).
//
//   java -cp .cache/emon-java/classes EngineTest          prints `ok NAME` per test and `EngineTest: N passed` ; exit 1 on a failure
//
// What they hold: the byte-source adapters give IDENTICAL JSON and HTML; a 512-byte ASYNC source (misses, fetch rounds,
// re-runs) gives the in-memory run's output over the slice's fixtures AND every PDF fixture; D040's encryption errors; the
// input-bytes limit is checked against the SIZE before any byte is read; a source that lies about its size is
// `source-changed`; several inputs as one document are refused; record and replay; the walkable Model, read from many
// threads; raster intake (an image is pages, its pixels are recorded and replayed without a codec, an OCR port reads it);
// assets (P3.13); the Renderer port's fulfiller (P6.2, D127).

import emon.Planrun;
import emon.Port;
import emon.RenderPort;
import emon.api.EmonError;
import emon.api.Engine;
import emon.api.ImgDec;
import emon.api.Input;
import emon.api.Intake;
import emon.api.Interpretation;
import emon.api.Model;
import emon.api.Node;
import emon.api.Ocr;
import emon.api.Options;
import emon.api.ByteSource;
import emon.api.TestHooks;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.channels.SeekableByteChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class EngineTest {
    static final Path ROOT = Path.of(System.getenv("EMON_ROOT") != null ? System.getenv("EMON_ROOT") : ".");
    static final String[] SLICE = {"h-plain", "h-keyword", "h-inverted-numbered", "h-numbered", "initial-image", "initial-vector", "furn-informative"};
    static int failures = 0;

    interface T {
        void run() throws Exception;
    }

    static void check(boolean ok, String what) {
        if (!ok) {
            failures++;
            System.out.println("  FAIL " + what);
        }
    }

    static byte[] read(String rel) {
        try {
            return Files.readAllBytes(ROOT.resolve(rel));
        } catch (IOException e) {
            throw new RuntimeException(e);
        }
    }

    static byte[] synth(String name) {
        return read("test/corpus/synth/pdf/" + name + ".pdf");
    }

    static List<Input> one(Input in) {
        return List.of(in);
    }

    static String js(Model m) {
        return m.toJson(new Options.Json(true));
    }

    static String flat(Model m) {
        return m.toJson(new Options.Json());
    }

    static Engine asyncEngine(int chunk) {
        Options.Config c = Options.Config.defaults();
        c.chunkSize = chunk;
        c.simulateAsync = true;
        return new Engine(c);
    }

    static Engine plain() {
        return new Engine(Options.Config.defaults());
    }

    static String errName(Throwable e) {
        return e instanceof EmonError ? ((EmonError) e).name() : e == null ? "" : "?" + e;
    }

    /** What convert says of b: {json, errname}. */
    static String[] resultOf(Engine e, byte[] b, String pw) {
        Input in = Input.bytes(b);
        if (pw != null) {
            in = in.withPassword(pw.getBytes(StandardCharsets.UTF_8));
        }
        try {
            return new String[] {flat(e.convert(one(in), Options.defaults())), ""};
        } catch (EmonError x) {
            return new String[] {"", x.name()};
        }
    }

    static String errOf(Engine e, List<Input> in, Options o) {
        try {
            e.convert(in, o);
            return "";
        } catch (EmonError x) {
            return x.name();
        }
    }

    /** A seekable channel over memory (what `Input.seekable` is given). */
    static SeekableByteChannel channel(byte[] b) {
        return new java.nio.channels.SeekableByteChannel() {
            long pos = 0;

            public int read(java.nio.ByteBuffer dst) {
                if (pos >= b.length) {
                    return -1;
                }
                int n = (int) Math.min(dst.remaining(), b.length - pos);
                dst.put(b, (int) pos, n);
                pos += n;
                return n;
            }

            public int write(java.nio.ByteBuffer src) {
                throw new UnsupportedOperationException();
            }

            public long position() {
                return pos;
            }

            public SeekableByteChannel position(long p) {
                pos = p;
                return this;
            }

            public long size() {
                return b.length;
            }

            public SeekableByteChannel truncate(long s) {
                throw new UnsupportedOperationException();
            }

            public boolean isOpen() {
                return true;
            }

            public void close() {
            }
        };
    }

    static void adapters() throws Exception {
        for (String name : SLICE) {
            byte[] b = synth(name);
            Engine e = plain();
            Options o = Options.defaults();
            Model by = e.convert(one(Input.bytes(b)), o);
            Options.Config tiny = Options.Config.defaults();
            tiny.chunkSize = 64;
            Map<String, Input> sections = new HashMap<>();
            sections.put("seek", Input.seekable(channel(b)));
            sections.put("spool", Input.spooled(new ByteArrayInputStream(b), 1L << 30));
            sections.put("copy", Input.of(ByteSource.copyOf(b)));
            sections.put("buffer", Input.bytes(java.nio.ByteBuffer.wrap(b)));
            String want = js(by), wantHtml = by.toHtml(new Options.Html());
            check(want.contains("\"paragraph\""), name + " has paragraphs");
            for (Map.Entry<String, Input> s : sections.entrySet()) {
                Model m = e.convert(one(s.getValue()), o);
                check(js(m).equals(want), name + ": " + s.getKey() + " JSON differs");
                check(m.toHtml(new Options.Html()).equals(wantHtml), name + ": " + s.getKey() + " HTML differs");
            }
            // a seekable source through a tiny SYNC cache: chunks filled inline, no miss ever
            Model m = new Engine(tiny).convert(one(Input.seekable(channel(b))), o);
            check(js(m).equals(want), name + ": sync chunks differ");
        }
    }

    static void async512() throws Exception {
        for (String name : SLICE) {
            byte[] b = synth(name);
            Options o = Options.defaults();
            Engine.Converted mem = plain().convertStats(one(Input.bytes(b)), o);
            check(mem.stats.attempts == 1 && mem.stats.fetchRounds == 0, "in memory: one attempt, no fetch");
            Engine.Converted asy = asyncEngine(512).convertStats(one(Input.bytes(b)), o);
            check(js(asy.model).equals(js(mem.model)) && asy.model.toHtml(new Options.Html()).equals(mem.model.toHtml(new Options.Html())), name + ": async differs from memory");
            check(asy.stats.fetchRounds >= 1 && asy.stats.attempts == asy.stats.fetchRounds + 1, name + ": it missed and re-ran");
            check(asy.stats.bytesFetched <= b.length && asy.stats.fetchRounds <= 24, name + ": never more than the input, inside FETCH_ROUNDS");
            Model seek = asyncEngine(512).convert(one(Input.seekable(channel(b))), o);
            check(js(seek).equals(js(mem.model)), name + ": async over a channel differs");
        }
    }

    static void everyPdfFixture() throws Exception {
        Engine mem = plain(), asy = asyncEngine(512);
        List<Path> files = new ArrayList<>();
        for (String dir : new String[] {"test/pdf", "test/pdf/p3", "test/content", "test/fuzz"}) {
            Path d = ROOT.resolve(dir);
            if (!Files.isDirectory(d)) {
                continue;
            }
            try (var s = Files.list(d)) {
                s.filter(p -> p.getFileName().toString().endsWith(".pdf")).forEach(files::add);
            }
        }
        files.sort(null);
        check(files.size() > 60, "found the fixtures: " + files.size());
        int ok = 0;
        for (Path f : files) {
            byte[] b = Files.readAllBytes(f);
            String[] a1 = resultOf(mem, b, null), a2 = resultOf(asy, b, null);
            check(a1[0].equals(a2[0]) && a1[1].equals(a2[1]), f + ": in memory and async 512 differ (" + a1[1] + " vs " + a2[1] + ")");
            if (a1[1].isEmpty()) {
                ok++;
            }
        }
        check(ok > 20, "only " + ok + " converted");
    }

    static void encryption() throws Exception {
        Engine e = plain();
        String[] plainR = resultOf(e, read("test/pdf/p3/plain.pdf"), null);
        check(plainR[1].isEmpty(), "plain converts");
        byte[] locked = read("test/pdf/p3/crypt-aes-128-user.pdf");
        check(resultOf(e, locked, null)[1].equals("password-required"), "no password");
        check(resultOf(e, locked, "wrong-password")[1].equals("password-incorrect"), "wrong password");
        String[] u = resultOf(e, locked, "user-secret");
        check(u[1].isEmpty() && u[0].equals(plainR[0]), "the user password: the plain twin's Model");
        String[] ow = resultOf(e, locked, "owner-secret");
        check(ow[1].isEmpty() && ow[0].equals(plainR[0]), "the owner password too");
        String[] em = resultOf(e, read("test/pdf/p3/crypt-aes-128-empty.pdf"), null);
        check(em[1].isEmpty() && em[0].equals(plainR[0]), "the empty user password is tried by itself");
        check(resultOf(e, read("test/pdf/p3/unsupported-pubsec.pdf"), null)[1].equals("encryption-unsupported"), "pubsec");
        Engine asy = asyncEngine(512);
        byte[] r6 = read("test/pdf/p3/crypt-aes-256-r6-user.pdf");
        check(resultOf(asy, r6, null)[1].equals("password-required"), "async, no password");
        check(resultOf(asy, r6, "nope")[1].equals("password-incorrect"), "async, wrong password");
        check(!Input.bytes(new byte[] {1}).withPassword("hunter2".getBytes(StandardCharsets.UTF_8)).toString().contains("hunter2"), "the password is in the Input's toString");
    }

    /** A source that must not be read: a size check that happens first never reads it. */
    static final class Unreadable implements ByteSource {
        final long n;

        Unreadable(long n) {
            this.n = n;
        }

        public long size() {
            return n;
        }

        public int readAt(long off, byte[] buf, int boff, int len) {
            throw new IllegalStateException("a source over the input-bytes limit was read");
        }
    }

    /** A source whose size says more than it has. */
    static final class Liar implements ByteSource {
        final byte[] b;
        final long n;

        Liar(byte[] b, long n) {
            this.b = b;
            this.n = n;
        }

        public long size() {
            return n;
        }

        public int readAt(long off, byte[] buf, int boff, int len) {
            if (off >= b.length) {
                return 0;
            }
            int k = (int) Math.min(len, b.length - off);
            System.arraycopy(b, (int) off, buf, boff, k);
            return k;
        }
    }

    static void limits() throws Exception {
        Options.Config c = Options.Config.defaults();
        c.limits = new int[][] {{0, 1000}};
        try {
            new Engine(c).convert(one(Input.of(new Unreadable(5000))), Options.defaults());
            check(false, "limit 1000, size 5000");
        } catch (EmonError e) {
            check(e.kind == EmonError.Kind.LIMIT && e.name().equals("input-bytes") && e.limit == 1000 && e.actual == 5000, "limit 1000, size 5000: " + e.getMessage());
        }
        check(errOf(plain(), one(Input.of(new Unreadable(5L << 30))), Options.defaults()).equals("input-bytes"), "5 GiB");
        try {
            Input.spooled(new ByteArrayInputStream(new byte[5000]), 1000);
            check(false, "spool");
        } catch (IOException e) {
            check(e.getMessage().startsWith("input-bytes"), "spool: " + e.getMessage());
        }
        // a limit deeper in kin is named too (pages), and does not leak into the next conversion
        Options.Config few = Options.Config.defaults();
        few.limits = new int[][] {{8, 1}};
        byte[] p3 = read("test/pdf/p3/plain.pdf");
        check(errOf(new Engine(few), one(Input.bytes(p3)), Options.defaults()).equals("pages"), "pages limit");
        check(errOf(plain(), one(Input.bytes(p3)), Options.defaults()).isEmpty(), "the limit leaked");
        // a breach deep in kin arrives as the typed payload (P10.10, D435): the name is kin's table's, the bound the override's, the number reached
        // the document's; a limit set in the options text reaches the same place
        Options.Parsed lim = Options.parse("limit.objects=10\n");
        try {
            new Engine(lim.config).convert(one(Input.bytes(p3)), lim.options);
            check(false, "limit.objects=10");
        } catch (EmonError x) {
            check(x.kind == EmonError.Kind.LIMIT && x.name().equals("objects") && x.limit == 10 && x.actual > 10, "limit.objects=10: " + x.getMessage());
        }
        try {
            Options.parse("limit.nonsense=10\n");
            check(false, "an unknown limit");
        } catch (IllegalArgumentException x) {
            check(!x.getMessage().isEmpty() && Options.isKey("limit.pages") && !Options.isKey("limit-pages"), "kin's grammar refuses an unknown limit: " + x.getMessage());
        }
        // the pixels bound is a named limit, checked from the header before a pixel is decoded
        Options.Config px = Options.Config.defaults();
        px.limits = new int[][] {{9, 1000}};
        check(errOf(new Engine(px), one(Input.bytes(read("test/image/png-rgb8.png"))), Options.defaults()).equals("pixels"), "the pixels bound");
    }

    static void liar() throws Exception {
        byte[] b = synth("h-plain");
        Options.Config c = Options.Config.defaults();
        c.chunkSize = 4096;
        check(errOf(new Engine(c), one(Input.of(new Liar(b, b.length + 10000))), Options.defaults()).equals("source-changed"), "sync liar");
        check(errOf(asyncEngine(512), one(Input.of(new Liar(b, b.length + 10000))), Options.defaults()).equals("source-changed"), "async liar");
    }

    static void refused() throws Exception {
        Engine e = plain();
        byte[] b = synth("h-plain");
        check(errOf(e, List.of(Input.bytes(b), Input.bytes(b)), Options.defaults()).equals("unsupported"), "two inputs");
        check(errOf(e, List.of(), Options.defaults()).equals("no-input"), "no input");
        check(errOf(e, one(Input.bytes(read("test/pdf/notpdf.pdf"))), Options.defaults()).equals("unsupported-format"), "not a PDF");
        Options always = Options.defaults(), never = Options.defaults();
        always.ocr = 4;
        never.ocr = 0;
        check(js(e.convert(one(Input.bytes(b)), always)).equals(js(e.convert(one(Input.bytes(b)), never))), "the OCR policy changed a born-digital Model");
        // images
        for (String[] t : new String[][] {{"tiff-jpeg.tif", "unsupported-image"}, {"jpeg-cmyk.jpg", "unsupported-image"},
            {"png-truncated.png", "undecodable"}, {"tiff-truncated.tif", "undecodable"}}) {
            check(errOf(e, one(Input.bytes(read("test/image/" + t[0]))), Options.defaults()).equals(t[1]), t[0] + " is " + t[1]);
        }
    }

    static void intake() throws Exception {
        Engine e = plain();
        List<Intake> v = e.intake(List.of(Input.bytes(synth("h-plain")), Input.bytes(read("test/pdf/p3/crypt-aes-128-empty.pdf"))));
        check(v.size() == 2 && v.get(0).format.equals("pdf") && v.get(0).pages == 2 && !v.get(0).encrypted && v.get(1).pages == 3 && v.get(1).encrypted, "intake of two");
        try {
            e.intake(one(Input.bytes(read("test/pdf/p3/crypt-aes-128-user.pdf"))));
            check(false, "locked intake");
        } catch (EmonError x) {
            check(x.name().equals("password-required"), "locked: " + x.name());
        }
        Model m = e.convert(one(Input.bytes(synth("h-plain"))), Options.defaults());
        check(m.source().pages == 2 && !m.source().encrypted, "the Model says its source");
        // stage 0 of an image reads no pixels
        List<Intake> iv = e.intake(List.of(Input.bytes(read("test/image/tiff-multi3-g4.tif")), Input.bytes(read("test/image/jpeg-420.jpg")), Input.bytes(synth("h-plain"))));
        check(iv.get(0).format.equals("tiff") && iv.get(0).pages == 3 && iv.get(1).format.equals("jpeg") && iv.get(1).pages == 1 && iv.get(2).format.equals("pdf") && iv.get(2).pages == 2, "image intake");
    }

    static void recordReplay() throws Exception {
        Engine e = plain();
        byte[] b = synth("h-plain");
        Options opts = Options.defaults();
        opts.ocr = 4;
        Engine.Converted rec = e.record(one(Input.bytes(b)), opts);
        Planrun.Transcript tr = rec.transcript;
        // at level 4 a born-digital page asks for its two rasters, the page with its text and without it; with no
        // Renderer each is answered `unsupported` and transcribed (two pages, four entries), and nothing is OCR'd
        check(tr.entries.size() == 4, "a born-digital page asks for its rasters at level 4: " + tr.entries.size() + " entries");
        // at level 0 it asks for nothing
        Options never = Options.defaults();
        never.ocr = 0;
        check(e.record(one(Input.bytes(b)), never).transcript.entries.isEmpty(), "at level 0: no entries");
        check(tr.inputs.size() == 1 && tr.inputs.get(0)[0] == 0 && tr.inputs.get(0)[1] == b.length, "inputs");
        Model r = e.replay(one(Input.bytes(b)), opts, tr);
        check(js(r).equals(js(rec.model)), "replay differs from record");
        try {
            e.replay(one(Input.bytes(synth("h-keyword"))), opts, tr);
            check(false, "another input's transcript");
        } catch (EmonError x) {
            check(x.name().equals("transcript-bad"), "another input's transcript: " + x.name());
        }
    }

    static void walk() throws Exception {
        Engine e = plain();
        Options o = Options.defaults();
        o.locale = "en-GB";
        Model m = e.convert(one(Input.bytes(synth("h-plain"))), o);
        Node root = m.root();
        check(root.kind().name().equals("document"), "root kind");
        Model.Attr a = root.attr("locale");
        check(a != null && a.kind == Model.AttrKind.TEXT && a.text.equals("en-GB"), "locale");
        check(flat(m).contains("\"locale\":\"en-GB\""), "the JSON has the locale");
        List<Node> top = root.children();
        check(!top.isEmpty() && top.get(0).kind().name().equals("section"), "top");
        int sec = top.get(0).index();
        List<Node> kids = top.get(0).children();
        check(kids.size() > 2 && kids.get(0).kind().name().equals("heading") && kids.get(0).text().equals("Field Notes on Soil Moisture"), "children");
        check(kids.get(0).sources().equals(List.of("text", "infer")), "sources");
        check(kids.get(0).conf() == 500, "conf");
        check(kids.get(0).parent() != null && kids.get(0).parent().index() == sec, "parent");
        check(root.parent() == null, "the root has a parent");
        List<Model.Region> rg = kids.get(0).regions();
        check(rg.size() == 1 && rg.get(0).page == 1 && rg.get(0).x0 == 7200 && rg.get(0).y0 == 9781, "regions");
        Model.Kind para = Model.Kind.named("paragraph");
        check(para != null && Model.Kind.named("nonsense") == null, "Kind.named");
        List<Node> all = m.find(para);
        for (int i = 1; i < all.size(); i++) {
            check(all.get(i - 1).index() < all.get(i).index(), "document order");
        }
        List<Model.Page> pages = m.pages();
        check(pages.size() == 2 && pages.get(0).number == 1 && pages.get(0).width == 61200 && pages.get(0).height == 79200 && pages.get(0).kind.equals("vector"), "pages");
        check(m.furniture().isEmpty() && m.dropped().isEmpty(), "furniture or dropped in a plain page");
        String j = flat(m);
        for (Node k : kids) {
            if (!k.kind().equals(para)) {
                continue;
            }
            String q = k.text().replace("\\", "\\\\").replace("\"", "\\\"");
            check(j.contains("\"text\":\"" + q + "\""), "JSON lacks " + k.text());
        }
        Options o2 = Options.defaults();
        o2.keepEvidence = true;
        String ev = e.convert(one(Input.bytes(synth("h-plain"))), o2).evidence();
        check(ev != null && ev.startsWith("{\"emon-evidence\""), "evidence");
        check(m.evidence() == null, "evidence kept without asking");
    }

    static void manyThreads() throws Exception {
        Model m = plain().convert(one(Input.bytes(synth("h-plain"))), Options.defaults());
        String want = flat(m);
        String[] got = new String[8];
        Thread[] ts = new Thread[8];
        for (int i = 0; i < 8; i++) {
            final int k = i;
            ts[i] = new Thread(null, () -> {
                for (Node c : m.root().children()) {
                    c.text();
                }
                got[k] = flat(m);
            }, "t" + i, 1L << 26);
            ts[i].start();
        }
        for (Thread t : ts) {
            t.join();
        }
        for (String g : got) {
            check(want.equals(g), "a concurrent read differs");
        }
    }

    static void modelMarks() throws Exception {
        Options.Config config = Options.Config.defaults();
        config.ocr = new FakeOcr("A😀Z");
        Options options = Options.defaults();
        options.keepEvidence = true;
        Model original = new Engine(config).convert(one(Input.bytes(read("test/image/png-phys300.png"))), options);
        Node node = original.find(Model.Kind.named("paragraph")).stream()
            .filter(n -> n.text().equals("A😀Z")).findFirst().orElseThrow();
        Options.Html html = new Options.Html();
        html.ids = true;
        String beforeJson = flat(original), beforeHtml = original.toHtml(html);
        int id = node.id();
        Model.Mark first = new Model.Mark(id, 1, 1, "symbol", "test/java.v1", Double.MIN_VALUE);
        Model.Mark tied = new Model.Mark(id, 1, 1, "other", "test/java.v1", -0.0);
        Model.Mark last = new Model.Mark(id, 2, 1, "last", "test/java.v1");
        for (Model.Mark invalid : List.of(
            new Model.Mark(id, 3, 1, "outside", "test"),
            new Model.Mark(id, 1, Integer.MAX_VALUE, "outside", "test"),
            new Model.Mark(original.root().id(), 0, 1, "root", "test"),
            new Model.Mark(id, 0, 1, "tag\n", "test"),
            new Model.Mark(id, 0, 1, "tag", "test", Double.NaN),
            new Model.Mark(id, 0, 1, "tag", "test", Double.POSITIVE_INFINITY))) {
            try {
                original.withMarks(List.of(invalid));
                check(false, "accepted invalid mark " + invalid);
            } catch (IllegalArgumentException expected) {
                // The original can still be used after a validation failure.
            }
        }
        List<Model.Mark> input = new ArrayList<>(List.of(last, first, tied));
        Model fork = original.withMarks(input);
        input.clear();
        check(fork != original && TestHooks.sharesModelBacking(fork, original), "the fork must share arenas and lock");
        check(fork.source() == original.source() && original.evidence() != null && fork.evidence().equals(original.evidence()),
            "the fork must retain intake and evidence");
        String markedJson = flat(fork);
        String marksKey = "\"marks\":";
        int arrayStart = markedJson.indexOf(marksKey);
        check(markedJson.startsWith("{\"emon\":\"1.3\"") && arrayStart >= 0, "Model 1.3 carries marks");
        int start = arrayStart + marksKey.length();
        String array = markedJson.substring(start, markedJson.indexOf(']', start) + 1);
        String tiny = "0." + "0".repeat(323) + "5";
        check(array.equals("[{\"tag\":\"symbol\",\"source\":\"test/java.v1\",\"start\":1,\"length\":1,\"confidence\":" + tiny
            + "},{\"tag\":\"other\",\"source\":\"test/java.v1\",\"start\":1,\"length\":1,\"confidence\":0}"
            + ",{\"tag\":\"last\",\"source\":\"test/java.v1\",\"start\":2,\"length\":1}]"),
            "mark order, scalar spans, and canonical confidence: " + array);
        check(js(fork).contains("\"marks\": ["), "pretty JSON retains marks");
        String markedHtml = fork.toHtml(html);
        check(markedHtml.contains("id=\"emon-" + id + "\" data-emon-marks=\"" + array.replace("\"", "&quot;") + "\">A😀Z</p>"),
            "the element keeps the id, text and same annotation data");
        Model cleared = fork.withMarks(List.of());
        check(beforeJson.equals(flat(original)) && beforeHtml.equals(original.toHtml(html))
            && beforeJson.equals(flat(cleared)) && beforeHtml.equals(cleared.toHtml(html))
            && markedJson.equals(flat(fork)), "marking or clearing changed another Model");
        check(flat(fork.withMarks(List.of(last))).contains("\"tag\":\"last\"")
            && !flat(fork.withMarks(List.of(last))).contains("\"tag\":\"symbol\""), "an overlay replaces earlier marks");
    }

    static void images() throws Exception {
        Engine e = plain();
        Model m = e.convert(one(Input.bytes(read("test/image/png-phys300.png"))), Options.defaults());
        List<Model.Page> pages = m.pages();
        check(pages.size() == 1 && pages.get(0).kind.equals("image"), "image pages");
        check(pages.get(0).width == 1152 && pages.get(0).height == 864, "page size " + pages.get(0).width + "x" + pages.get(0).height);
        check(m.source().format.equals("png"), "format");
        String j = flat(m);
        check(j.contains("\"source\":{\"format\":\"png\",\"pages\":1}") && j.contains("\"dpi\":300,\"px\":[48,36]") && !j.contains("dpi-unknown"), "json: " + j);
        m = e.convert(one(Input.bytes(read("test/image/png-rgb8.png"))), Options.defaults());
        check(flat(m).contains("dpi-unknown"), "an image with no resolution is flagged");
        m = e.convert(one(Input.bytes(read("test/image/tiff-multi3-rgb-lzw.tif"))), Options.defaults());
        int[][] want = {{1, 1152, 864}, {2, 960, 720}, {3, 792, 600}};
        List<Model.Page> ps = m.pages();
        check(ps.size() == 3, "three frames");
        for (int i = 0; i < Math.min(3, ps.size()); i++) {
            check(ps.get(i).number == want[i][0] && ps.get(i).width == want[i][1] && ps.get(i).height == want[i][2], "frame " + i);
        }
        for (Node c : m.root().children()) {
            check(c.kind().name().equals("break"), "an image page has a " + c.kind().name() + " with no OCR port");
        }
        // an image through a source that misses is the in-memory one
        for (String name : new String[] {"png-rgba8.png", "jpeg-444.jpg", "tiff-multi3-g4.tif", "tiff-tiled16.tif"}) {
            byte[] b = read("test/image/" + name);
            Model a = e.convert(one(Input.bytes(b)), Options.defaults());
            Model c = asyncEngine(64).convert(one(Input.bytes(b)), Options.defaults());
            check(js(a).equals(js(c)), name + ": the async run differs");
        }
    }

    static Map<String, byte[]> files(Planrun.Transcript tr) {
        Map<String, byte[]> m = new HashMap<>();
        for (Planrun.File f : tr.toFiles()) {
            m.put(f.name, f.bytes);
        }
        return m;
    }

    static void imageRecordReplay() throws Exception {
        Engine e = plain();
        byte[] in = read("test/image/tiff-multi3-gray-none.tif");
        Engine.Converted rec = e.record(one(Input.bytes(in)), Options.defaults());
        Planrun.Transcript tr = rec.transcript;
        check(tr.entries.size() == 9, "entries: " + tr.entries.size());
        int[] ids = {1, 2, 3, 260, 272, 516, 528, 772, 784};
        int[][] want = {{0, 2}, {1, 2}, {1, 2}, {0, 2}, {1, 3}, {0, 2}, {1, 3}, {0, 2}, {1, 3}};
        for (int i = 0; i < Math.min(9, tr.entries.size()); i++) {
            Planrun.Entry en = tr.entries.get(i);
            check(en.round == want[i][0] && en.req[1] == want[i][1] && en.req[2] == ids[i], "entry " + i + ": round " + en.round + " kind " + en.req[1] + " id " + en.req[2]);
            check((en.req[1] == 2 && en.req[7] >= 0) == (en.bitmap != null), "entry " + i + ": a decode keeps its pixels and an unsupported OCR has none");
            check(en.req[1] != 3 || en.ans[3] == 2, "entry " + i + ": OCR without a port is `unsupported`");
        }
        Planrun.Transcript t2 = Planrun.fromFiles(files(tr));
        Model r = e.replay(one(Input.bytes(in)), Options.defaults(), t2);
        check(js(r).equals(js(rec.model)), "the replay differs from the recording");
        try {
            e.replay(one(Input.bytes(read("test/image/tiff-multi3-rgb-lzw.tif"))), Options.defaults(), t2);
            check(false, "a replay of another image did not miss");
        } catch (EmonError x) {
            // the request is not in the transcript
        }
        check(js(e.convert(one(Input.bytes(in)), Options.defaults())).equals(js(rec.model)), "convert differs from record");
    }

    /** A fake OCR port that returns one word in a line through the same builders as a real adapter. */
    static final class FakeOcr implements Ocr {
        private final String word;

        FakeOcr() {
            this("Hello");
        }

        FakeOcr(String word) {
            this.word = word;
        }

        public Planrun.Answer fulfil(Planrun.Request req, Map<Integer, Port.Bitmap> bm, boolean keep) {
            Port.Cells c = Port.newCells();
            int at = emon.Oil.oilTessBegin(c, req.id(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
            emon.Oil.oilTessBlock(c, at, 10, 10, 100, 30, -1, 0, 0, 0, 0);
            emon.Oil.oilLine(c, at, 10, 10, 100, 30, 0, 1, -1, 0, 10, 35, 110, 35, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            int w = emon.Oil.oilWord(c, at, 10, 10, 100, 30, 0, 900, 0, 0, -1, 1);
            word.codePoints().forEach(cp -> emon.Oil.oilWordCp(c, at, w, cp));
            emon.Oil.oilEnd(c, at);
            return new Planrun.Answer(Port.cellsVec(c));
        }

        public List<String[]> producer() {
            List<String[]> p = new ArrayList<>();
            p.add(new String[] {"engine", "fake"});
            return p;
        }
    }

    static Engine withOcr() {
        Options.Config c = Options.Config.defaults();
        c.ocr = new FakeOcr();
        return new Engine(c);
    }

    static List<Integer> kinds(Planrun.Transcript tr) {
        List<Integer> k = new ArrayList<>();
        for (Planrun.Entry en : tr.entries) {
            k.add(en.req[1]);
        }
        return k;
    }

    static void ocrPort() throws Exception {
        byte[] in = read("test/image/png-phys300.png");
        Options o = Options.defaults();
        Engine.Converted rec = withOcr().record(one(Input.bytes(in)), o);
        String j = js(rec.model);
        for (String w : new String[] {"\"text\": \"Hello\"", "\"ocr\": 2", "\"ocr-only\""}) {
            check(j.contains(w), w + " is not in the JSON");
        }
        check(kinds(rec.transcript).equals(List.of(2, 2, 3, 3, 3)), "kinds " + kinds(rec.transcript));
        check(rec.transcript.producer.size() == 1 && rec.transcript.producer.get(0)[0].equals("engine") && rec.transcript.producer.get(0)[1].equals("fake"), "producer");
        Map<String, byte[]> fs = files(rec.transcript);
        check(new String(fs.get("transcript.edn"), StandardCharsets.UTF_8).contains(":producer {:engine \"fake\"}"), "the producer is in the file");
        Planrun.Transcript t2 = Planrun.fromFiles(fs);
        check(t2.producer.size() == 1, "the producer is read back");
        check(js(plain().replay(one(Input.bytes(in)), o, t2)).equals(j), "the replay differs from the recording");
        Options never = o.copy();
        never.ocr = 0;
        Engine.Converted rn = withOcr().record(one(Input.bytes(in)), never);
        String jn = js(rn.model);
        check(kinds(rn.transcript).equals(List.of(2, 2)) && !jn.contains("Hello") && !jn.contains("\"ocr\""), "never: " + kinds(rn.transcript));
        check(js(plain().convert(one(Input.bytes(in)), o)).equals(jn), "no port is not `never`");

        // a scanned PDF page is OCR'd and a born-digital one keeps its text layer
        byte[] scan = read("test/corpus/synth/scan/h-keyword.pdf");
        Engine.Converted sr = withOcr().record(one(Input.bytes(scan)), o);
        List<Planrun.Entry> es = sr.transcript.entries;
        // Decode, discovery, then bounded missing-line crops (D670).
        check(es.size() >= 2 && es.size() <= 18 && es.get(0).req[1] == 2 && es.get(1).req[1] == 3 && es.get(0).round == 0 && es.get(1).round == 1, "scan kinds " + kinds(sr.transcript));
        for (Planrun.Entry en : es.subList(2, es.size())) {
            check(en.round == 2 && en.req[1] == 3 && en.req[4] == 7 && en.req[8] > 0 && en.req[9] > 0, "invalid missing-line crop");
        }
        check(es.get(0).req[6] == 1 && es.get(0).bitmap != null, "the DCT filter, with the pixels an engine will read");
        String sj = js(sr.model);
        check(sj.contains("\"kind\": \"scanned\"") && sj.contains("Hello"), "scanned");
        check(js(plain().replay(one(Input.bytes(scan)), o, Planrun.fromFiles(files(sr.transcript)))).equals(sj), "the scan replay differs");
        String none = js(plain().convert(one(Input.bytes(scan)), o));
        check(!none.contains("Hello") && !none.contains("\"ocr\"") && none.contains("\"kind\": \"vector\""), "no port: the page has no text");
        byte[] born = synth("h-plain");
        Engine.Converted br = withOcr().record(one(Input.bytes(born)), o);
        check(br.transcript.entries.isEmpty(), "healthy text should need no render or OCR at the default effort");
        check(js(plain().convert(one(Input.bytes(born)), o)).equals(js(br.model)), "the port changed a born-digital Model");
    }

    static void assets() throws Exception {
        Engine e = plain();
        Model.Kind figure = Model.Kind.named("figure");
        Model m0 = e.convert(one(Input.bytes(read("test/assets/dct-rgb.pdf"))), Options.defaults());
        check(m0.assets().isEmpty() && m0.find(figure).size() == 1 && !js(m0).contains("\"assets\"") && !m0.toHtml(new Options.Html()).contains("<img"), "assets off is not off");
        Options o = Options.defaults();
        o.assets = Options.Assets.IMAGES;
        Model m = e.convert(one(Input.bytes(read("test/assets/dct-rgb.pdf"))), o);
        List<Model.Asset> a = m.assets();
        check(a.size() == 1, a.size() + " assets");
        Model.Asset a0 = a.get(0);
        check(a0.id() == 0 && a0.name().equals("a0.jpg") && a0.mediaType().equals("image/jpeg") && a0.origin().equals("embedded") && a0.from().equals("dct"), "asset 0");
        check(a0.width() == 24 && a0.height() == 16 && a0.uses().size() == 1 && a0.sha256().length() == 64, "asset dimensions");
        byte[] b = a0.bytes();
        check(b.length >= 2 && (b[0] & 0xFF) == 0xFF && (b[1] & 0xFF) == 0xD8, "not a JPEG");
        List<Node> figs = m.find(figure);
        check(figs.size() == 1 && figs.get(0).asset() != null && figs.get(0).asset().id() == 0 && a0.uses().get(0).node == figs.get(0).id(), "the figure is asset 0");
        check(m.assetFiles().size() == 1 && m.assetFiles().get(0).name.equals("a0.jpg"), "files");
        check(Arrays.equals(b, m.withMarks(List.of()).assets().get(0).bytes()), "a Model fork retains asset bytes");
        Options.Html inl = new Options.Html(), ext = new Options.Html(), omit = new Options.Html();
        ext.assets = Options.HtmlAssets.EXTERNAL;
        ext.assetPrefix = "img/";
        omit.assets = Options.HtmlAssets.OMIT;
        check(m.toHtml(inl).contains("<img src=\"data:image/jpeg;base64,/9j/") && m.toHtml(ext).contains("<img src=\"img/a0.jpg\"") && !m.toHtml(omit).contains("<img"), "the three HTML modes");
        Model p = e.convert(one(Input.bytes(read("test/assets/flate-rgb8.pdf"))), o);
        List<Model.Asset> pa = p.assets();
        check(pa.size() == 1 && pa.get(0).mediaType().equals("image/png") && pa.get(0).origin().equals("decoded") && pa.get(0).from().equals("flate")
            && (pa.get(0).bytes()[0] & 0xFF) == 0x89 && pa.get(0).bytes()[1] == 0x50, "a Flate image is not a decoded PNG");
        Model c = e.convert(one(Input.bytes(read("test/assets/jpx.pdf"))), o);
        String why = c.find(figure).get(0).noAsset();
        check(c.assets().isEmpty() && "codec".equals(why), "jpx: " + why);
        Options of = o.copy();
        of.assets = Options.Assets.FIGURES;
        Model f = e.convert(one(Input.bytes(read("test/assets/dct-rgb.pdf"))), of);
        check(js(f).equals(js(m).replaceFirst("\"assets\": \"images\"", "\"assets\": \"figures\"")), "figures is not images");
        Model n = e.convert(one(Input.bytes(synth("h-plain"))), o);
        check(n.assets().isEmpty() && js(n).contains("\"assets\": []"), "an empty table");
        // through a 512-byte async source: the same files
        for (String name : new String[] {"dct-rgb", "flate-rgb8", "place-twice", "smask", "indexed16"}) {
            byte[] bb = read("test/assets/" + name + ".pdf");
            Model mem = plain().convert(one(Input.bytes(bb)), o);
            Model asy = asyncEngine(512).convert(one(Input.bytes(bb)), o);
            check(js(asy).equals(js(mem)) && asy.toHtml(new Options.Html()).equals(mem.toHtml(new Options.Html())), name + ": the async run differs");
            List<Model.AssetFile> fa = asy.assetFiles(), fm = mem.assetFiles();
            check(fa.size() == fm.size(), name + ": file count");
            for (int i = 0; i < Math.min(fa.size(), fm.size()); i++) {
                check(fa.get(i).name.equals(fm.get(i).name) && Arrays.equals(fa.get(i).bytes, fm.get(i).bytes), name + ": file " + i + " differs");
            }
        }
    }

    /**
     * A JBIG2 and JPX decoder that records what it was handed and answers a fixed bitmap: the request names the image's bytes (the input's own) and the
     * globals (kin's, in the unit's payload), and the fulfiller must be given both.
     */
    static final class SeenCodecs implements Options.PdfCodecs {
        final List<int[]> seen = new ArrayList<>();

        public ImgDec.PdfPix jpx(byte[] data, long max) throws ImgDec.Fail {
            throw new ImgDec.Fail(ImgDec.UNSUPPORTED, "not read by this codec");
        }

        public ImgDec.PdfPix jbig2(byte[] data, byte[] globals, long max) {
            seen.add(new int[] {data.length, globals.length});
            byte[] px = new byte[64 * 32];
            for (int i = 0; i < px.length; i++) {
                px[i] = (byte) (i % 3 == 0 ? 0 : 255);
            }
            return new ImgDec.PdfPix(64, 32, 1, px, true);
        }
    }

    static void decodeImg() throws Exception {
        Options o = Options.defaults();
        o.assets = Options.Assets.IMAGES;
        Model.Kind figure = Model.Kind.named("figure");
        // DCT that cannot pass through (a /Decode) and CCITT: the host's own codecs, no port configured
        String[][] cases = {{"dct-decode", "dct", "24", "16"}, {"dct-a85-decode", "dct", "24", "16"}, {"ccitt-g4", "ccitt", "70", "24"},
            {"ccitt-g4-align", "ccitt", "70", "24"}, {"ccitt-g3-1d", "ccitt", "70", "24"}, {"ccitt-g3-1d-noeol", "ccitt", "70", "24"},
            {"ccitt-g3-1d-align", "ccitt", "70", "24"}, {"ccitt-g3-1d-align-noeol", "ccitt", "70", "24"}, {"ccitt-g3-2d", "ccitt", "70", "24"}};
        for (String[] c : cases) {
            Model m = plain().convert(one(Input.bytes(read("test/assets/" + c[0] + ".pdf"))), o);
            List<Model.Asset> a = m.assets();
            check(a.size() == 1 && a.get(0).mediaType().equals("image/png") && a.get(0).origin().equals("decoded") && a.get(0).from().equals(c[1])
                && a.get(0).width() == Integer.parseInt(c[2]) && a.get(0).height() == Integer.parseInt(c[3]) && (a.get(0).bytes()[0] & 0xFF) == 0x89,
                c[0] + ": not a decoded PNG of " + c[1]);
        }
        // what this host does not read says `codec`: JPX, JBIG2
        for (String name : new String[] {"jpx", "jbig2-globals"}) {
            Model m = plain().convert(one(Input.bytes(read("test/assets/" + name + ".pdf"))), o);
            String why = m.find(figure).get(0).noAsset();
            check(m.assets().isEmpty() && "codec".equals(why), name + ": " + why);
        }
        // JBIG2 with its globals, through an embedder's PdfCodecs: the fulfiller sees the image's bytes and the globals (the payload)
        SeenCodecs seen = new SeenCodecs();
        Options.Config cfg = Options.Config.defaults();
        cfg.pdfCodecs = seen;
        Engine e = new Engine(cfg);
        byte[] jb = read("test/assets/jbig2-globals.pdf");
        Model m = e.convert(one(Input.bytes(jb)), o);
        List<Model.Asset> a = m.assets();
        check(a.size() == 1 && a.get(0).from().equals("jbig2") && a.get(0).width() == 64 && a.get(0).height() == 32 && a.get(0).origin().equals("decoded"), "the JBIG2 asset");
        check(seen.seen.size() == 1 && seen.seen.get(0)[0] > 20 && seen.seen.get(0)[1] == 21, "the fulfiller saw the image's bytes and 21 bytes of globals");
        // a transcript of that run replays without the codecs, also through an async source
        Engine.Converted rec = e.record(one(Input.bytes(jb)), o);
        Model r = plain().replay(one(Input.bytes(jb)), o, rec.transcript);
        check(js(r).equals(js(m)) && r.assetFiles().size() == m.assetFiles().size() && Arrays.equals(r.assetFiles().get(0).bytes, m.assetFiles().get(0).bytes), "the replay is not the run");
        for (String name : new String[] {"dct-decode", "ccitt-g4", "ccitt-g4-mask", "dct-smask"}) {
            byte[] b = read("test/assets/" + name + ".pdf");
            Engine.Converted live = plain().record(one(Input.bytes(b)), o);
            Model asy = asyncEngine(512).replay(one(Input.bytes(b)), o, live.transcript);
            check(js(asy).equals(js(live.model)) && asy.assetFiles().size() == live.model.assetFiles().size(), name + ": the replay through an async source is not the run");
        }
    }

    /** A fake Renderer: a flat RGB page of known size, so the fulfiller's records, cuts and failures are what is tested. */
    static final class FakeRenderer implements RenderPort.Renderer {
        int calls = 0;
        final boolean exact;

        FakeRenderer(boolean exact) {
            this.exact = exact;
        }

        public Port.Bitmap render(RenderPort.Source input, byte[] password, RenderPort.Request req) throws RenderPort.RenderError {
            calls++;
            if (req.layer == RenderPort.LAYER_NO_WATERMARK) {
                throw new RenderPort.RenderError(true, "no watermark layer");
            }
            if (req.page > 0) {
                throw new RenderPort.RenderError(false, "page " + req.page);
            }
            int w = RenderPort.pixelsOf(100, req.dpi), h = RenderPort.pixelsOf(50, req.dpi);
            Port.Bitmap whole = new Port.Bitmap(w, h, 3, new byte[w * h * 3]);
            for (int i = 0; i < whole.d.length; i++) {
                whole.d[i] = (byte) (i * 7);
            }
            return req.clip == null ? whole : RenderPort.cut(whole, req.clip);
        }

        public int layers() {
            return 0b00111;
        }

        public boolean exactCrop() {
            return exact;
        }
    }

    // The engine registry (D925): registration held to kin's table, routing by the engine a request names, unread-never-blank, an answer held to what was registered.
    static final class StubAdapter implements emon.api.OcrEngines.Adapter {
        final emon.api.OcrEngines.AdapterInfo i = new emon.api.OcrEngines.AdapterInfo();
        emon.api.OcrEngines.Reading r = new emon.api.OcrEngines.Reading();
        boolean closed;
        int reads;

        StubAdapter(int engine, int caps, int flags) {
            i.name = "stub";
            i.engine = engine;
            i.caps = caps;
            i.flags = flags;
        }

        public emon.api.OcrEngines.AdapterInfo info() {
            return i;
        }

        public emon.api.OcrEngines.Reading read(Planrun.Request req, Map<Integer, Port.Bitmap> bm, boolean keep) {
            reads++;
            return r;
        }

        public void close() {
            closed = true;
        }
    }

    static String refusal(Runnable a) {
        try {
            a.run();
            return "";
        } catch (emon.ffi.Unavailable e) {
            return e.getMessage();
        }
    }

    static void engineRegistry() throws Exception {
        Port.Cells c = Port.newCells();
        emon.Plan.rqOcrEnd(c, emon.Plan.rqOcr(c, 7, 1, 3, 0, 0, 0, 0, 0));
        Planrun.Request req = new Planrun.Request(Port.cellsVec(c));
        Map<Integer, Port.Bitmap> bm = Map.of(1, new Port.Bitmap(4, 4, 1, new byte[16]));
        emon.api.OcrEngines e1 = new emon.api.OcrEngines();
        StubAdapter bad = new StubAdapter(99, 0, 4);
        check(refusal(() -> e1.add(bad)).startsWith("adapter-engine-unknown") && bad.closed, "an engine the table does not know is refused by name and closed");
        check(refusal(() -> e1.add(new StubAdapter(1, 0xffffffff, 4))).startsWith("adapter-caps-beyond-engine"), "caps beyond the ceiling");
        check(refusal(() -> e1.add(new StubAdapter(1, 0, 1))).startsWith("adapter-abi-unsupported"), "an async adapter");
        check(refusal(() -> e1.add(new StubAdapter(1, 0, 2))).startsWith("adapter-remote-refused"), "a remote adapter without allowRemote");
        check(e1.describe().isEmpty(), "a refused adapter did not register");
        Planrun.Answer a0 = e1.fulfil(req, bm, false);
        check(a0.rec.length == 4 && a0.rec[2] == 7 && a0.rec[3] == emon.Plan.psUnsupported(), "no adapter: unsupported");
        StubAdapter pp = new StubAdapter(2, 0, 4);
        emon.api.OcrEngines e2 = new emon.api.OcrEngines();
        e2.add(pp);
        check(e2.fulfil(req, bm, false).rec[3] == emon.Plan.psUnsupported() && pp.reads == 0, "routed by the engine the request names");
        for (int[] sw : new int[][] {{emon.api.OcrEngines.UNSUPPORTED, emon.Plan.psUnsupported()}, {emon.api.OcrEngines.FAILED, emon.Plan.psFailed()}}) {
            StubAdapter t = new StubAdapter(1, 0, 4);
            t.r.status = sw[0];
            t.r.reason = "pack-missing:tess-fast-deu";
            emon.api.OcrEngines e3 = new emon.api.OcrEngines();
            e3.add(t);
            Planrun.Answer a = e3.fulfil(req, bm, false);
            check(a.rec.length == 4 && a.rec[3] == sw[1], "an adapter that cannot read leaves the page unread");
            List<String> notes = e3.notes();
            check(notes.size() == 1 && notes.get(0).contains("pack-missing:tess-fast-deu"), "the reason is noted");
        }
        StubAdapter liar = new StubAdapter(1, 0, 4);
        liar.r.rec = new int[] {8, emon.Plan.pkOcr(), 4, 0, 0, 0, 0, 0};
        emon.api.OcrEngines e4 = new emon.api.OcrEngines();
        e4.add(liar);
        String msg = "";
        try {
            e4.fulfil(req, bm, false);
        } catch (Planrun.PlanError e) {
            msg = e.getMessage();
        }
        check(msg.contains("ocr-adapter-invalid: stub"), "an answer to another request is `ocr-adapter-invalid`: " + msg);
        e4.close();
        check(liar.closed, "close closes the adapters");
        java.nio.file.Path dir = java.nio.file.Files.createTempDirectory("emon-engines-");
        try {
            emon.api.OcrEngines e5 = new emon.api.OcrEngines();
            e5.setAdapterDir(dir.toString());
            Options ppAlone = Options.defaults();
            ppAlone.ocrEngine = 8;
            e5.defaults(ppAlone);
            e5.defaults(Options.defaults());
            check(e5.describe().isEmpty(), "an empty adapter directory registers nothing");
            emon.api.OcrEngines e6 = new emon.api.OcrEngines();
            e6.setAdapterDir(dir + "/nope");
            check(refusal(() -> e6.defaults(Options.defaults())).contains("not a directory"), "a wrong adapter directory is an error");
        } finally {
            java.nio.file.Files.delete(dir);
        }
    }


    // Async and remote adapters (D935): an adapter that answers later through a CompletableFuture, a request that times out or is cancelled (unread, never blank, the reason noted), and a
    // remote adapter (app code over java.net.http against a fake OCR server on the loopback) whose transcript replays byte for byte with the server gone.
    static final class LaterAdapter implements emon.api.OcrEngines.AsyncAdapter {
        final emon.api.OcrEngines.AdapterInfo i = new emon.api.OcrEngines.AdapterInfo();
        final java.util.concurrent.CompletableFuture<emon.api.OcrEngines.Reading> pending = new java.util.concurrent.CompletableFuture<>();
        final java.util.concurrent.CountDownLatch started = new java.util.concurrent.CountDownLatch(1);
        volatile boolean closed, cancelledByRegistry;
        final boolean never;

        LaterAdapter(int flags, boolean never) {
            i.name = "tesseract";
            i.engine = 1;
            i.caps = emon.api.Readings.caps();
            i.flags = flags;
            this.never = never;
        }

        public emon.api.OcrEngines.AdapterInfo info() {
            return i;
        }

        public java.util.concurrent.CompletableFuture<emon.api.OcrEngines.Reading> start(Planrun.Request req, Map<Integer, Port.Bitmap> bm, boolean keep) {
            java.util.concurrent.CompletableFuture<emon.api.OcrEngines.Reading> out = new java.util.concurrent.CompletableFuture<>();
            started.countDown();
            if (!never) {
                java.util.concurrent.CompletableFuture.runAsync(() -> out.complete(emon.api.Readings.lines(req, List.of(List.of(new emon.api.Readings.Word("Hello", 0, 0, 3, 2, 900))))),
                    java.util.concurrent.CompletableFuture.delayedExecutor(20, java.util.concurrent.TimeUnit.MILLISECONDS));
            }
            out.whenComplete((r, t) -> {
                if (out.isCancelled()) {
                    cancelledByRegistry = true;
                }
            });
            return out;
        }

        public void close() {
            closed = true;
        }
    }

    /** A remote adapter: app code that posts the pixels to a service and reads its words back. This library does no HTTP of its own. */
    static final class CloudOcr implements emon.api.OcrEngines.AsyncAdapter {
        final java.net.http.HttpClient client = java.net.http.HttpClient.newHttpClient();
        final String url;

        CloudOcr(String url) {
            this.url = url;
        }

        public emon.api.OcrEngines.AdapterInfo info() {
            emon.api.OcrEngines.AdapterInfo i = new emon.api.OcrEngines.AdapterInfo();
            i.name = "tesseract";
            i.engine = 1;
            i.caps = emon.api.Readings.caps();
            i.flags = emon.api.OcrEngines.REMOTE | emon.api.OcrEngines.THREADSAFE;
            i.observed = "cloud-ocr 2.1";
            i.producer.add(new String[] {"engine", "cloud-ocr"});
            i.producer.add(new String[] {"service", "cloud-ocr 2.1"});
            return i;
        }

        public java.util.concurrent.CompletableFuture<emon.api.OcrEngines.Reading> start(Planrun.Request req, Map<Integer, Port.Bitmap> bm, boolean keep) {
            Port.Bitmap b = emon.api.Readings.bitmap(req, bm);
            java.net.http.HttpRequest hr = java.net.http.HttpRequest.newBuilder(java.net.URI.create(url))
                .header("X-Width", Integer.toString(b.w)).header("X-Height", Integer.toString(b.h))
                .POST(java.net.http.HttpRequest.BodyPublishers.ofByteArray(b.d)).build();
            java.util.concurrent.CompletableFuture<java.net.http.HttpResponse<String>> call = client.sendAsync(hr, java.net.http.HttpResponse.BodyHandlers.ofString());
            java.util.concurrent.CompletableFuture<emon.api.OcrEngines.Reading> out = new java.util.concurrent.CompletableFuture<>();
            call.whenComplete((resp, err) -> {
                if (err != null || resp.statusCode() != 200) {
                    out.complete(failedReading(err != null ? "remote-unreachable" : "remote-status-" + resp.statusCode()));
                    return;
                }
                // the service answers `Hello,2,4,20,8,900;remote,24,4,20,8,880` for one line: text,x,y,w,h,conf
                List<emon.api.Readings.Word> line = new ArrayList<>();
                for (String w : resp.body().split(";")) {
                    String[] f = w.split(",");
                    line.add(new emon.api.Readings.Word(f[0], Integer.parseInt(f[1]), Integer.parseInt(f[2]), Integer.parseInt(f[3]), Integer.parseInt(f[4]), Integer.parseInt(f[5])));
                }
                out.complete(emon.api.Readings.lines(req, List.of(line, List.of(),
                        List.of(new emon.api.Readings.Word("Second", 2, 20, 26, 8, 915)))));
            });
            out.whenComplete((r, t) -> {
                if (out.isCancelled()) {
                    call.cancel(true); // the registry gave up: end the call
                }
            });
            return out;
        }

        public void close() {
            // the JDK's HttpClient has nothing to close
        }
    }

    static emon.api.OcrEngines.Reading failedReading(String why) {
        emon.api.OcrEngines.Reading r = new emon.api.OcrEngines.Reading();
        r.status = emon.api.OcrEngines.FAILED;
        r.reason = why;
        return r;
    }

    static void asyncAdapters() throws Exception {
        Port.Cells c = Port.newCells();
        emon.Plan.rqOcrEnd(c, emon.Plan.rqOcr(c, 5, 1, 3, 0, 0, 0, 0, 0));
        Planrun.Request req = new Planrun.Request(Port.cellsVec(c));
        Map<Integer, Port.Bitmap> bm = Map.of(1, new Port.Bitmap(4, 4, 1, new byte[16]));
        // completes later
        emon.api.OcrEngines e = new emon.api.OcrEngines();
        LaterAdapter ok = new LaterAdapter(0, false);
        e.addAsync(ok);
        check(e.describe().size() == 1 && (e.describe().get(0).flags & emon.api.OcrEngines.ASYNC) != 0, "the registry says it is async");
        Planrun.Answer a = e.fulfil(req, bm, false);
        check(a.rec.length > 4 && a.rec[3] == 0, "an async answer");
        // the same rules: a sync adapter that says it is async, remote without allowRemote, an unknown engine
        check(refusal(() -> new emon.api.OcrEngines().add(new StubAdapter(1, 0, 1))).startsWith("adapter-abi-unsupported"), "a sync adapter that says it is async");
        LaterAdapter remote = new LaterAdapter(emon.api.OcrEngines.REMOTE, false);
        check(refusal(() -> new emon.api.OcrEngines().addAsync(remote)).startsWith("adapter-remote-refused") && remote.closed, "a remote async adapter without allowRemote");
        LaterAdapter nobody = new LaterAdapter(0, false);
        nobody.i.engine = 99;
        check(refusal(() -> new emon.api.OcrEngines().addAsync(nobody)).startsWith("adapter-engine-unknown"), "an unknown engine");
        // too slow: unread with a reason, and the adapter's future is cancelled
        emon.api.OcrEngines slow = new emon.api.OcrEngines();
        LaterAdapter never = new LaterAdapter(0, true);
        slow.setTimeout(50);
        slow.addAsync(never);
        Planrun.Answer t = slow.fulfil(req, bm, false);
        check(t.rec.length == 4 && t.rec[3] != 0, "a timeout is unread, never blank");
        check(slow.notes().equals(List.of("tesseract: failed timeout")), "the timeout is noted");
        check(never.cancelledByRegistry, "the registry cancelled the adapter's future");
        // cancel
        emon.api.OcrEngines canc = new emon.api.OcrEngines();
        LaterAdapter hang = new LaterAdapter(0, true);
        canc.addAsync(hang);
        java.util.concurrent.CompletableFuture<Planrun.Answer> run = java.util.concurrent.CompletableFuture.supplyAsync(() -> canc.fulfil(req, bm, false));
        hang.started.await();
        Thread.sleep(50);
        canc.cancel();
        Planrun.Answer ca = run.get(10, java.util.concurrent.TimeUnit.SECONDS);
        check(ca.rec.length == 4 && ca.rec[3] != 0 && hang.cancelledByRegistry, "a cancelled request is unread");
        check(canc.notes().equals(List.of("tesseract: failed cancelled")), "the cancel is noted: " + canc.notes());
        canc.close();
        // a remote adapter against a fake server; the transcript replays with the server down
        int[] hits = {0};
        com.sun.net.httpserver.HttpServer srv = com.sun.net.httpserver.HttpServer.create(new java.net.InetSocketAddress("127.0.0.1", 0), 0);
        srv.createContext("/ocr", x -> {
            hits[0]++;
            x.getRequestBody().readAllBytes();
            byte[] body = "Hello,2,4,20,8,900;remote,24,4,20,8,880".getBytes(StandardCharsets.UTF_8);
            x.sendResponseHeaders(200, body.length);
            x.getResponseBody().write(body);
            x.close();
        });
        srv.start();
        emon.api.OcrEngines cloud = new emon.api.OcrEngines();
        cloud.allowRemote(true);
        cloud.addAsync(new CloudOcr("http://127.0.0.1:" + srv.getAddress().getPort() + "/ocr"));
        Options.Config cfg = Options.Config.defaults();
        cfg.ocr = cloud;
        byte[] in = read("test/image/png-phys300.png");
        Options o = Options.defaults();
        Engine.Converted rec = new Engine(cfg).record(one(Input.bytes(in)), o);
        String j = js(rec.model);
        check(hits[0] > 0 && j.contains("Hello remote") && j.contains("Second"), "the service was read: " + hits[0]);
        Map<String, byte[]> fs = files(rec.transcript);
        String edn = new String(fs.get("transcript.edn"), StandardCharsets.UTF_8);
        check(edn.contains("cloud-ocr 2.1"), "the transcript says which service read it");
        srv.stop(0);
        int before = hits[0];
        Model r = plain().replay(one(Input.bytes(in)), o, Planrun.fromFiles(fs));
        check(js(r).equals(j) && r.toHtml(new Options.Html()).equals(rec.model.toHtml(new Options.Html())) && hits[0] == before, "the replay with the server down differs from the recording");
        String down = js(new Engine(cfg).convert(one(Input.bytes(in)), o));
        check(!down.contains("Hello") && !down.equals(j), "a conversion with the service down reads nothing");
        check(cloud.notes().stream().anyMatch(n -> n.contains("remote-unreachable")), "the failure is noted: " + cloud.notes());
        cloud.close();
    }

    // The packs (D928): the hook's four decisions, never and a hook, a download the app supplies, events and cancel, engines() and prepare().
    static byte[] realEnglish() throws Exception {
        for (String c : new String[] {".cache/native/aarch64-apple-darwin/share/tessdata/eng.traineddata", ".cache/tessdata/eng.traineddata", "share/emon/tessdata/eng.traineddata"}) {
            Path p = ROOT.resolve(c);
            if (Files.isRegularFile(p)) {
                return Files.readAllBytes(p);
            }
        }
        return null;
    }

    static String lastNote(emon.api.OcrEngines e) {
        List<String> n = e.notes();
        return n.isEmpty() ? "" : n.get(n.size() - 1);
    }

    static String statusLine(emon.api.Packs.PackStatus st) {
        String l = st.state.text();
        if (st.state == emon.api.Packs.State.DOWNLOADING && !st.mirror.isEmpty()) {
            l += "@" + st.mirror.replaceAll("127\\.0\\.0\\.1:\\d+", "HOST");
        }
        if (st.state == emon.api.Packs.State.FAILED) {
            l += ":" + (st.reason.contains(":") ? st.reason.substring(0, st.reason.indexOf(':')) : st.reason) + ":" + st.willRetry;
        }
        return l;
    }

    static void packHosting() throws Exception {
        Port.Cells c = Port.newCells();
        emon.Plan.rqOcrEnd(c, emon.Plan.rqOcr(c, 7, 1, 3, 0, 0, 0, 0, 0));
        Planrun.Request req = new Planrun.Request(Port.cellsVec(c));
        Map<Integer, Port.Bitmap> bm = Map.of(1, new Port.Bitmap(4, 4, 1, new byte[16]));
        Path root = Files.createTempDirectory("emon-hosting-");
        try {
            java.util.function.Function<String, emon.api.OcrEngines> fresh = n -> {
                emon.api.OcrEngines e = new emon.api.OcrEngines();
                e.packs().setStore(root.resolve(n));
                StubAdapter a = new StubAdapter(1, 0, 4);
                a.i.needs = 1;
                a.r.status = emon.api.OcrEngines.FAILED;
                a.r.reason = "stub-read";
                e.add(a);
                e.packs().setMode(emon.api.Packs.Mode.CACHE);
                return e;
            };
            // the hook's request names each file with its hash, size and URLs in priority order; the app's mirrors extend the defaults or replace them
            String sha = "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2";
            String r2 = "https://emon-packs.3sln.com/sha256/" + sha;
            String gh = "https://github.com/3sln/emon/releases/download/packs/tess-fast-eng@1-eng.traineddata";
            emon.api.OcrEngines e = fresh.apply("hook");
            List<String> got = new ArrayList<>();
            e.packs().onPackNeeded(r -> {
                got.clear();
                for (emon.api.Packs.PackFileRequest f : r.files) {
                    got.add(f.name + " " + f.sha256 + " " + f.bytes + " " + String.join(" ", f.urls));
                }
                return emon.api.Packs.PackDecision.decline();
            });
            e.fulfil(req, bm, false);
            check(got.equals(List.of("eng.traineddata " + sha + " 4113088 " + r2 + " " + gh)), "R2 first, then the release asset: " + got);
            e.packs().setMirrors(List.of("https://cdn.example/p/", "https://x.example/{id}/{rev}/{file}?h={sha}"), false);
            e.fulfil(req, bm, false);
            check(got.equals(List.of("eng.traineddata " + sha + " 4113088 " + r2 + " " + gh + " https://cdn.example/p/sha256/" + sha + " https://x.example/tess-fast-eng/1/eng.traineddata?h=" + sha)), "the app's mirrors come after: " + got);
            e.packs().setMirrors(List.of("https://cdn.example/p"), true);
            e.fulfil(req, bm, false);
            check(got.equals(List.of("eng.traineddata " + sha + " 4113088 https://cdn.example/p/sha256/" + sha)), "or replace the defaults: " + got);
            // older revisions go, newer ones and other packs stay
            Path ps = Files.createDirectories(root.resolve("prune"));
            for (String d : new String[] {"tess-fast-eng@1", "tess-fast-eng@2", "tess-fast-eng@3", "tess-fast-engx@1", "tess-osd@1", "tess-fast-eng"}) {
                Files.createDirectories(ps.resolve(d));
            }
            emon.api.TestHooks.pruneOlderRevs(ps, "tess-fast-eng", 2);
            check(!Files.exists(ps.resolve("tess-fast-eng@1")) && Files.exists(ps.resolve("tess-fast-eng@2")) && Files.exists(ps.resolve("tess-fast-eng@3"))
                    && Files.exists(ps.resolve("tess-fast-engx@1")) && Files.exists(ps.resolve("tess-osd@1")) && Files.exists(ps.resolve("tess-fast-eng")), "only older revisions of that pack are pruned");
            byte[] eng = realEnglish();
            if (eng == null) {
                System.out.println("  SKIP packs hosting: no eng.traineddata under ROOT");
                return;
            }
            byte[] bad = eng.clone();
            bad[10] ^= 1;
            // the default downloader against a fake server: the first mirror is down, the second serves the file
            int[] hits = {0, 0};
            byte[][] body = {eng};
            com.sun.net.httpserver.HttpServer srv = com.sun.net.httpserver.HttpServer.create(new java.net.InetSocketAddress(java.net.InetAddress.getLoopbackAddress(), 0), 0);
            srv.createContext("/down", x -> {
                hits[0]++;
                x.sendResponseHeaders(404, -1);
                x.close();
            });
            srv.createContext("/good", x -> {
                hits[1]++;
                x.sendResponseHeaders(200, body[0].length);
                x.getResponseBody().write(body[0]);
                x.close();
            });
            srv.start();
            try {
                String base = "http://127.0.0.1:" + srv.getAddress().getPort();
                emon.api.OcrEngines d = fresh.apply("dl");
                d.packs().setMode(emon.api.Packs.Mode.AUTO);
                d.packs().setMirrors(List.of(base + "/down/{id}", base + "/good/{sha}"), true);
                d.packs().setFetcher(new emon.api.PackDownloader(d.packs()));
                List<String> seq = new ArrayList<>();
                d.packs().addStatusListener(st -> {
                    String l = statusLine(st);
                    if (st.id.equals("tess-fast-eng") && (seq.isEmpty() || !seq.get(seq.size() - 1).equals(l))) {
                        seq.add(l);
                    }
                });
                check(d.packs().status("tess-fast-eng").state == emon.api.Packs.State.MISSING, "missing before");
                d.packs().ensure("tess-fast-eng");
                check(seq.equals(List.of("queued", "downloading", "downloading@http://HOST/down/tess-fast-eng", "downloading@http://HOST/good/" + sha, "verifying", "ready")) && hits[0] == 1 && hits[1] == 1, "queued, downloading from the second mirror, verifying, ready: " + seq);
                check(d.packs().status("tess-fast-eng").state == emon.api.Packs.State.READY && !d.packs().summary().busy && d.packs().summary().progress() == 1.0, "ready, not busy");
                check(Files.isRegularFile(root.resolve("dl/tess-fast-eng@1/eng.traineddata")), "kept in the store");
                // a mirror that serves other bytes: failed with a reason, will retry, nothing kept
                body[0] = bad;
                emon.api.OcrEngines f = fresh.apply("dl2");
                f.packs().setMode(emon.api.Packs.Mode.AUTO);
                f.packs().setMirrors(List.of(base + "/good/{sha}"), true);
                f.packs().setFetcher(new emon.api.PackDownloader(f.packs()));
                emon.api.Packs.PackStatus[] last = {null};
                f.packs().addStatusListener(st -> last[0] = st);
                check(refusal(() -> f.packs().ensure("tess-fast-eng")).startsWith("pack-fetch-failed:tess-fast-eng"), "other bytes everywhere: the fetch fails");
                check(last[0].state == emon.api.Packs.State.FAILED && last[0].reason.contains("other bytes") && last[0].willRetry && !f.packs().summary().busy, "failed, with why, and it will retry: " + last[0].reason);
                check(!Files.exists(root.resolve("dl2/tess-fast-eng@1")), "nothing kept");
            } finally {
                srv.stop(0);
            }
            // bytes the app provides pass through verifying to ready, or to failed
            for (byte[] data : new byte[][] {eng, bad}) {
                emon.api.OcrEngines p = fresh.apply(data == eng ? "pv1" : "pv2");
                List<String> seq = new ArrayList<>();
                p.packs().addStatusListener(st -> seq.add(statusLine(st)));
                p.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.provideBytes(data));
                p.fulfil(req, bm, false);
                check(seq.equals(data == eng ? List.of("verifying", "ready") : List.of("verifying", "failed:pack-hash-mismatch:false")), "provided: " + seq);
            }
            // an older revision stays while the new one fails and goes once it verifies
            Path older = Files.createDirectories(root.resolve("pv3/tess-fast-eng@0"));
            emon.api.OcrEngines q = fresh.apply("pv3");
            q.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.provideBytes(bad));
            q.fulfil(req, bm, false);
            check(Files.exists(older), "a failed download leaves the older revision");
            q.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.provideBytes(eng));
            q.fulfil(req, bm, false);
            check(!Files.exists(older) && Files.exists(root.resolve("pv3/tess-fast-eng@1/eng.traineddata")), "the older revision goes once the new one verifies");
        } finally {
            try (var w = Files.walk(root)) {
                w.sorted(java.util.Comparator.reverseOrder()).forEach(q -> q.toFile().delete());
            }
        }
    }

    static void packSurface() throws Exception {
        byte[] eng = realEnglish();
        if (eng == null) {
            System.out.println("  SKIP packs: no eng.traineddata under ROOT");
            return;
        }
        byte[] tampered = eng.clone();
        tampered[100] ^= 1;
        Port.Cells c = Port.newCells();
        emon.Plan.rqOcrEnd(c, emon.Plan.rqOcr(c, 7, 1, 3, 0, 0, 0, 0, 0));
        Planrun.Request req = new Planrun.Request(Port.cellsVec(c));
        Map<Integer, Port.Bitmap> bm = Map.of(1, new Port.Bitmap(4, 4, 1, new byte[16]));
        Path root = Files.createTempDirectory("emon-packs-");
        try {
            java.util.function.Function<Integer, emon.api.OcrEngines> fresh = n -> {
                emon.api.OcrEngines e = new emon.api.OcrEngines();
                e.packs().setStore(root.resolve("store" + n));
                StubAdapter a = new StubAdapter(1, 0, 4);
                a.i.needs = 1;
                a.r.status = emon.api.OcrEngines.FAILED;
                a.r.reason = "stub-read";
                e.add(a);
                return e;
            };
            // never: the page is unread with pack-missing, the adapter is not asked, and a hook is not asked either
            emon.api.OcrEngines e1 = fresh.apply(1);
            int[] asked = {0};
            e1.packs().onPackNeeded(r -> {
                asked[0]++;
                return emon.api.Packs.PackDecision.provideBytes(eng);
            });
            check(e1.fulfil(req, bm, false).rec[3] == emon.Plan.psUnsupported() && asked[0] == 0, "never wins over the hook (it is not asked)");
            check(lastNote(e1).contains("pack-missing:tess-fast-eng"), "the page is unread with pack-missing");
            String stateNever = e1.state();
            check(stateNever.contains("\"name\":\"tesseract\"") && stateNever.contains("\"registered\":true") && stateNever.contains("\"state\":\"unavailable\""), "engines() says tesseract is registered and unavailable: " + stateNever);
            check(e1.prepare("").contains("\"verdict\":\"blocked\""), "prepare is blocked under never");
            // cache + provide: verified, kept, the adapter reads and is given its view
            emon.api.OcrEngines e2 = fresh.apply(2);
            e2.packs().setMode(emon.api.Packs.Mode.CACHE);
            e2.packs().onPackNeeded(r -> {
                asked[0]++;
                check(r.pack.equals("tess-fast-eng") && r.engine.equals("tesseract") && r.bytes == eng.length, "the hook is told the pack");
                return emon.api.Packs.PackDecision.provideBytes(eng);
            });
            e2.fulfil(req, bm, false);
            check(asked[0] == 1 && lastNote(e2).equals("stub: failed stub-read") && Files.isRegularFile(root.resolve("store2/tess-fast-eng@1/eng.traineddata")), "provided bytes are verified, kept and the adapter reads");
            check(Files.isRegularFile(root.resolve("store2/.views/tesseract/eng.traineddata")), "the adapter's view holds the pack");
            check(e2.state().contains("\"installed\":true"), "engines() sees the installed pack");
            e2.fulfil(req, bm, false);
            check(asked[0] == 1, "an installed pack is not asked for again");
            // tampered bytes are refused and nothing is kept
            emon.api.OcrEngines e3 = fresh.apply(3);
            e3.packs().setMode(emon.api.Packs.Mode.CACHE);
            e3.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.provideBytes(tampered));
            e3.fulfil(req, bm, false);
            check(lastNote(e3).contains("pack-hash-mismatch:tess-fast-eng") && !Files.exists(root.resolve("store3/tess-fast-eng@1/eng.traineddata")), "tampered bytes are refused and nothing is kept");
            // a provided path (a file) and a decline
            Path file = root.resolve("app-eng.traineddata");
            Files.write(file, eng);
            emon.api.OcrEngines e4 = fresh.apply(4);
            e4.packs().setMode(emon.api.Packs.Mode.CACHE);
            e4.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.providePath(file.toString()));
            e4.fulfil(req, bm, false);
            check(lastNote(e4).equals("stub: failed stub-read"), "a provided path is verified and used");
            emon.api.OcrEngines e5 = fresh.apply(5);
            e5.packs().setMode(emon.api.Packs.Mode.CACHE);
            e5.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.decline());
            e5.fulfil(req, bm, false);
            check(lastNote(e5).contains("pack-missing:tess-fast-eng"), "a decline leaves the page unread");
            // auto: a fetch with no download supplied, then with one: events and verification
            emon.api.OcrEngines e6 = fresh.apply(6);
            e6.packs().setMode(emon.api.Packs.Mode.AUTO);
            check(e6.prepare("").contains("\"verdict\":\"downloadable\""), "prepare is downloadable under auto");
            e6.fulfil(req, bm, false);
            check(lastNote(e6).contains("pack-fetch-unavailable:tess-fast-eng"), "no download supplied: pack-fetch-unavailable (the library has no HTTP client)");
            List<String> seen = new ArrayList<>();
            e6.packs().onPackEvent(ev -> {
                seen.add(ev.kind + (ev.byApp ? "a" : "l"));
                return false;
            });
            e6.packs().setFetcher((pack, name, bytes, progress) -> {
                progress.test(bytes / 2);
                progress.test(bytes);
                return eng;
            });
            e6.fulfil(req, bm, false);
            check(seen.equals(List.of("1l", "2l", "2l", "3l")) && lastNote(e6).equals("stub: failed stub-read"), "a supplied download: START, PROGRESS, DONE, then the adapter reads: " + seen);
            // the app's own ensure, and a cancel from the progress callback
            emon.api.OcrEngines e7 = fresh.apply(7);
            e7.packs().setMode(emon.api.Packs.Mode.AUTO);
            List<String> seen7 = new ArrayList<>();
            e7.packs().setFetcher((pack, name, bytes, progress) -> {
                progress.test(bytes / 2);
                return eng;
            });
            e7.packs().onPackEvent(ev -> {
                seen7.add(ev.kind + (ev.byApp ? "a" : "l"));
                return ev.kind == emon.api.Packs.EVENT_PROGRESS;
            });
            check(refusal(() -> e7.packs().ensure("tess-fast-eng")).startsWith("pack-fetch-cancelled:tess-fast-eng") && seen7.equals(List.of("1a", "2a", "5a")), "a cancel from the progress callback: " + seen7);
            check(!Files.exists(root.resolve("store7/tess-fast-eng@1/eng.traineddata")), "a cancelled pack is not kept");
            e7.packs().onPackEvent(null);
            e7.packs().ensure("tess-fast-eng");
            check(Files.isRegularFile(root.resolve("store7/tess-fast-eng@1/eng.traineddata")), "ensure fetches ahead of time");
            // a download that is not the catalogue's
            emon.api.OcrEngines e8 = fresh.apply(8);
            e8.packs().setMode(emon.api.Packs.Mode.AUTO);
            e8.packs().setFetcher((pack, name, bytes, progress) -> tampered);
            check(refusal(() -> e8.packs().ensure("tess-fast-eng")).startsWith("pack-hash-mismatch:tess-fast-eng"), "a tampered download is refused");
            // substitute: only another implementation of the same OIL engine
            emon.api.OcrEngines e9 = fresh.apply(9);
            e9.packs().setMode(emon.api.Packs.Mode.CACHE);
            e9.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.substitute("ppocr"));
            e9.fulfil(req, bm, false);
            check(lastNote(e9).contains("pack-substitute-differs:ppocr"), "another engine would answer under its own name");
            e9.packs().onPackNeeded(r -> emon.api.Packs.PackDecision.substitute("tesseract"));
            e9.fulfil(req, bm, false);
            check(lastNote(e9).contains("pack-substitute-unavailable:tesseract"), "no other adapter of the engine is registered");
            StubAdapter second = new StubAdapter(1, 0, 4);
            second.i.name = "second";
            second.r.status = emon.api.OcrEngines.FAILED;
            second.r.reason = "second-read";
            e9.add(second);
            e9.fulfil(req, bm, false);
            check(second.reads == 1 && lastNote(e9).equals("second: failed second-read"), "the app's substitute is another adapter of the same engine");
        } finally {
            try (var w = Files.walk(root)) {
                w.sorted(java.util.Comparator.reverseOrder()).forEach(q -> q.toFile().delete());
            }
        }
    }

    static void renderPort() throws Exception {
        FakeRenderer r = new FakeRenderer(false);
        RenderPort.Fulfiller f = RenderPort.Fulfiller.forInput(r, 0, new RenderPort.Input(ByteSource.of(new byte[4]), null));
        Planrun.Answer a = f.fulfil(new Planrun.Request(new int[] {7, Planrun.KIND_RENDER, 1, 0, 0, 72, 0}));
        check(a.rec.length == 8 && a.rec[3] == 0 && a.rec[4] == 100 && a.rec[5] == 50 && a.rec[6] == 3 && a.rec[7] == 72 && a.bitmap != null, "a render answers its size");
        Planrun.Answer c = f.fulfil(new Planrun.Request(new int[] {11, Planrun.KIND_CROP, 2, 0, 0, 72, 0, 10, 5, 20, 10}));
        check(c.rec[4] == 20 && c.rec[5] == 10 && r.calls == 1, "a crop is the cut of the kept whole page: one render");
        Port.Bitmap whole = r.render(null, null, new RenderPort.Request(0, 72, 0, null));
        boolean same = true;
        for (int y = 0; y < 10; y++) {
            for (int x = 0; x < 20; x++) {
                for (int k = 0; k < 3; k++) {
                    same &= c.bitmap.d[(y * 20 + x) * 3 + k] == whole.d[((y + 5) * 100 + x + 10) * 3 + k];
                }
            }
        }
        check(same, "the crop law: the same pixels, cut out");
        Planrun.Answer u = f.fulfil(new Planrun.Request(new int[] {7, Planrun.KIND_RENDER, 3, 0, 0, 72, 3}));
        check(u.rec[3] == 2 && u.rec.length == 4, "an unsupported layer is `unsupported`");
        Planrun.Answer bad = f.fulfil(new Planrun.Request(new int[] {7, Planrun.KIND_RENDER, 4, 0, 5, 72, 0}));
        check(bad.rec[3] == 1, "a failed render is `failed`");
        try {
            f.fulfil(new Planrun.Request(new int[] {7, Planrun.KIND_RENDER, 5, 9, 0, 72, 0}));
            check(false, "an unknown input");
        } catch (Planrun.PlanError e) {
            check(e.name.equals("fulfil-failed"), "an unknown input is fulfil-failed");
        }
        // an Engine with a Renderer renders a born-digital page at level 4 (it asks for its rasters) and asks for nothing at level 0, where
        // it is the same Engine as one with none
        Options.Config cfg = Options.Config.defaults();
        FakeRenderer er = new FakeRenderer(true);
        cfg.renderer = er;
        byte[] born = synth("h-plain");
        Options never = Options.defaults();
        never.ocr = 0;
        check(js(new Engine(cfg).convert(one(Input.bytes(born)), never)).equals(js(plain().convert(one(Input.bytes(born)), never))) && er.calls == 0,
            "at level 0 an Engine with a Renderer is the same Engine and renders nothing");
        Options opts = Options.defaults();
        opts.ocr = 4;
        new Engine(cfg).convert(one(Input.bytes(born)), opts);
        check(er.calls > 0, "at level 4 a born-digital page is rendered");
    }

    // ---------------------------------------------------------------------------- parallel execution (P10.2, D505-D508)
    //
    // `parallel` = N: N workers fulfil a round's requests at once, and the page units AHEAD of the loop's are looked at (dry attempts) so that what they will
    // ask is being answered meanwhile. None of it may show in the result: the Model, the transcript (every entry) and the number of times a port is called are
    // the serial run's, at every N; the limit overrides of the conversion are in force on the workers, and a conversion's workers have ended when it has.

    /** An OCR engine that takes its time and counts the readings going at once and in all. */
    static final class SlowOcr implements Ocr {
        final java.util.concurrent.atomic.AtomicInteger now = new java.util.concurrent.atomic.AtomicInteger(), peak = new java.util.concurrent.atomic.AtomicInteger(),
            calls = new java.util.concurrent.atomic.AtomicInteger();
        final FakeOcr inner = new FakeOcr();

        public Planrun.Answer fulfil(Planrun.Request req, Map<Integer, Port.Bitmap> bm, boolean keep) {
            int n = now.incrementAndGet();
            peak.accumulateAndGet(n, Math::max);
            calls.incrementAndGet();
            try {
                Thread.sleep(60);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            Planrun.Answer a = inner.fulfil(req, bm, keep);
            now.decrementAndGet();
            return a;
        }

        public List<String[]> producer() {
            return inner.producer();
        }
    }

    /** A renderer that answers every page, counts its calls, and may panic on one page. */
    static final class CountingRenderer implements RenderPort.Renderer {
        final java.util.concurrent.atomic.AtomicInteger calls = new java.util.concurrent.atomic.AtomicInteger();
        final int panicPage;

        CountingRenderer(int panicPage) {
            this.panicPage = panicPage;
        }

        public Port.Bitmap render(RenderPort.Source input, byte[] password, RenderPort.Request req) throws RenderPort.RenderError {
            calls.incrementAndGet();
            if (req.page == panicPage) {
                throw new IllegalStateException("the renderer broke on page " + req.page);
            }
            byte[] px = new byte[20 * 30 * 3];
            for (int i = 0; i < px.length; i++) {
                px[i] = (byte) (i * 7 + req.layer * 50);
            }
            Port.Bitmap whole = new Port.Bitmap(20, 30, 3, px);
            return req.clip == null ? whole : RenderPort.cut(whole, req.clip);
        }

        public int layers() {
            return 1;
        }

        public boolean exactCrop() {
            return false;
        }
    }

    static Engine parEngine(Ocr ocr, RenderPort.Renderer r, int n) {
        Options.Config c = Options.Config.defaults();
        c.ocr = ocr;
        c.renderer = r;
        c.parallel = n;
        return new Engine(c);
    }

    /** The transcript's entries, comparably. */
    static List<String> entriesOf(Planrun.Transcript tr) {
        List<String> out = new ArrayList<>();
        for (Planrun.Entry e : tr.entries) {
            out.add(e.round + " " + Arrays.toString(e.req) + " " + Arrays.toString(e.ans));
        }
        return out;
    }

    static void parallelModel() throws Exception {
        byte[] tiff = read("test/image/tiff-multi3-rgb-lzw.tif");
        Options o = Options.defaults();
        SlowOcr one0 = new SlowOcr();
        Engine.Converted c0 = parEngine(one0, null, 1).record(one(Input.bytes(tiff)), o);
        String j0 = js(c0.model);
        check(one0.peak.get() == 1 && one0.calls.get() == 9, "a serial run reads one page at a time: peak " + one0.peak.get() + " calls " + one0.calls.get());
        for (int n : new int[] {2, 3, 4, 8}) {
            SlowOcr slow = new SlowOcr();
            Engine.Converted c = parEngine(slow, null, n).record(one(Input.bytes(tiff)), o);
            check(js(c.model).equals(j0), "parallel=" + n + ": the Model differs from the serial one");
            check(entriesOf(c.transcript).equals(entriesOf(c0.transcript)), "parallel=" + n + ": the transcript differs from the serial one");
            check(slow.calls.get() == one0.calls.get(), "parallel=" + n + ": every page is read once (a look ahead's answer is used, not asked again): " + slow.calls.get());
            check(slow.peak.get() >= 2 && slow.peak.get() <= n, "parallel=" + n + ": the pages ahead are read while the loop is on one, at most N at once: peak " + slow.peak.get());
        }
        // limit.workers is the most the option is served with: 1 is serial whatever is asked
        SlowOcr capped = new SlowOcr();
        Options.Config cfg = Options.Config.defaults();
        cfg.ocr = capped;
        cfg.parallel = 8;
        cfg.limits = new int[][] {{16, 1}};
        check(js(new Engine(cfg).convert(one(Input.bytes(tiff)), o)).equals(j0) && capped.peak.get() == 1, "limit.workers=1 is serial: peak " + capped.peak.get());
    }

    static void parallelPorts() throws Exception {
        // Default effort must exercise both healthy text and the fallback for broken fonts.
        Options o = Options.defaults();
        Map<String, byte[]> docs = new java.util.LinkedHashMap<>();
        for (String n : SLICE) {
            docs.put(n, synth(n));
        }
        docs.put("tl-broken-unmapped", synth("tl-broken-unmapped"));
        docs.put("h-keyword scan", read("test/corpus/synth/scan/h-keyword.pdf"));
        docs.put("multi-frame tiff", read("test/image/tiff-multi3-rgb-lzw.tif"));
        for (Map.Entry<String, byte[]> d : docs.entrySet()) {
            CountingRenderer fake0 = new CountingRenderer(-1);
            SlowOcr ocr0 = new SlowOcr();
            Engine.Converted c0 = parEngine(ocr0, fake0, 1).record(one(Input.bytes(d.getValue())), o);
            if (d.getKey().equals("tl-broken-unmapped")) {
                check(fake0.calls.get() == 4 && ocr0.calls.get() > 0, "both pages should reach the renderer and OCR");
            }
            for (int n : new int[] {2, 4, 8}) {
                CountingRenderer fake = new CountingRenderer(-1);
                SlowOcr ocr = new SlowOcr();
                Engine.Converted c = parEngine(ocr, fake, n).record(one(Input.bytes(d.getValue())), o);
                String what = d.getKey() + " at parallel=" + n;
                check(js(c.model).equals(js(c0.model)), what + ": the Model differs");
                check(entriesOf(c.transcript).equals(entriesOf(c0.transcript)), what + ": the transcript differs");
                check(fake.calls.get() == fake0.calls.get() && ocr.calls.get() == ocr0.calls.get(),
                    what + ": the ports are called " + fake.calls.get() + "/" + ocr.calls.get() + " times, not " + fake0.calls.get() + "/" + ocr0.calls.get());
            }
        }
    }

    /** A codec that says which pixel bound it was given: the one the workers see. */
    static final class BoundCodecs implements Options.PdfCodecs {
        final List<Long> seen = java.util.Collections.synchronizedList(new ArrayList<>());

        public ImgDec.PdfPix jpx(byte[] data, long max) throws ImgDec.Fail {
            seen.add(max);
            throw new ImgDec.Fail(ImgDec.UNSUPPORTED, "no");
        }

        public ImgDec.PdfPix jbig2(byte[] data, byte[] globals, long max) throws ImgDec.Fail {
            seen.add(max);
            throw new ImgDec.Fail(ImgDec.UNSUPPORTED, "no");
        }
    }

    static void parallelLimits() throws Exception {
        // `limit.pixels` is read where a port decodes (kind 9): on a worker thread. The table is process-wide here (D436) and a conversion with overrides holds
        // it exclusively, so a worker, which runs inside that scope, sees it; no other conversion runs while it is held, so none sees it.
        Options o = Options.defaults();
        o.assets = Options.Assets.IMAGES;
        byte[] doc = read("test/assets/jbig2-globals.pdf");
        for (int n : new int[] {1, 4}) {
            BoundCodecs codecs = new BoundCodecs();
            Options.Config c = Options.Config.defaults();
            c.pdfCodecs = codecs;
            c.limits = new int[][] {{9, 12345}};
            c.parallel = n;
            new Engine(c).convert(one(Input.bytes(doc)), o);
            check(codecs.seen.equals(List.of(12345L)), "parallel=" + n + ": the codec was given " + codecs.seen + ", not the conversion's bound");
        }
        // two engines side by side, one bounded, one not, each converting from several threads
        BoundCodecs tight = new BoundCodecs(), free = new BoundCodecs();
        Options.Config ct = Options.Config.defaults(), cf = Options.Config.defaults();
        ct.pdfCodecs = tight;
        ct.limits = new int[][] {{9, 777}};
        ct.parallel = 4;
        cf.pdfCodecs = free;
        cf.parallel = 4;
        Engine et = new Engine(ct), ef = new Engine(cf);
        Thread[] ts = new Thread[8];
        for (int i = 0; i < ts.length; i++) {
            final Engine e = i % 2 == 0 ? et : ef;
            ts[i] = new Thread(null, () -> {
                try {
                    e.convert(one(Input.bytes(doc)), o);
                } catch (EmonError x) {
                    check(false, "a conversion failed: " + x);
                }
            }, "conv-" + i, 1L << 29);
            ts[i].start();
        }
        for (Thread t : ts) {
            t.join();
        }
        check(tight.seen.equals(List.of(777L, 777L, 777L, 777L)), "the bounded engine's workers saw " + tight.seen + ": its bound, every time");
        check(free.seen.equals(List.of(268435456L, 268435456L, 268435456L, 268435456L)), "the other's saw " + free.seen + ": the default, never the first's");
    }

    static void parallelPanic() throws Exception {
        byte[] doc = synth("tl-broken-unmapped");
        for (int n : new int[] {1, 4}) {
            boolean reached = false;
            try {
                parEngine(null, new CountingRenderer(0), n).convert(one(Input.bytes(doc)), Options.defaults());
            } catch (EmonError e) {
                // the Engine's own named error for a panic of a port (internal), the same at every N
                reached = e.name().equals("internal");
            }
            check(reached, "parallel=" + n + ": a port that panics is the conversion's `internal` error");
        }
    }

    static void run(String name, T t) {
        int before = failures;
        try {
            t.run();
        } catch (Throwable e) {
            failures++;
            System.out.println("  FAIL " + name + ": " + e);
            e.printStackTrace(System.out);
        }
        System.out.println((failures == before ? "ok   " : "FAIL ") + name);
    }

    static Interpretation.Observation word(String text, int x, int y, int r, int b) {
        return new Interpretation.Observation(text, 1, y, x, y, r, b, 990, 0, false);
    }

    static void interpretOcr() throws Exception {
        String pack = "010en--\ttotal\n020en--\tsubtotal\n";
        var resolved = plain().resolve(Input.bytes(synth("receipt-modifiers")), Options.defaults(), pack, "en-US");
        var doc = resolved.document();
        check(doc.node(-1) == null && doc.node(doc.nodeCount()) == null, "invalid facet owner");
        boolean found = false;
        for (int id = 0; id < doc.nodeCount(); id++) {
            var node = doc.node(id);
            check(node.attr("metadata") == null, "raw metadata hidden");
            for (var record : node.metadata()) {
                if ("total".equals(record.get("key")) && "field".equals(record.get("kind"))) {
                    found = "14.42".equals(record.get("amount")) && record.get("facet") instanceof Integer;
                }
            }
        }
        check(found, "typed total metadata");
        String json = resolved.toJson();
        check(json.equals("{\"document\":" + resolved.document().toJson(new Options.Json()) + ",\"index\":" + resolved.index() + "}")
                && json.contains("\"facet\":0") && json.contains("\"key\":\"total\"") && json.contains("pageObject"), "resolved PDF");
        var simple = List.of(word("Total", 0, 0, 4000, 1000), word("8.25", 5000, 0, 8000, 1000));
        var plain = Interpretation.interpretOcr(simple, pack, "en-US", null);
        check(plain.annotations().contains("\"role\":\"total\"") && plain.annotations().contains("8.25"), "normalized total");
        try {
            Interpretation.interpretOcr(List.of(word("X", 1, 1, 1, 3)), pack, "", null);
            check(false, "invalid word accepted");
        } catch (IllegalArgumentException expected) { }
        var primary = List.of(word("Subtotal", 10, 40, 60, 50), word("merged", 10, 10, 60, 35), word("🍊", 10, 0, 60, 5));
        var crops = new ArrayList<>(List.of(
            word("Tea", 10, 10, 60, 20), word("1.20T", 80, 10, 110, 20),
            word("Cake", 10, 25, 60, 35), word("2,30", 80, 25, 110, 35),
            word("3.50", 80, 40, 110, 50), word("Total", 10, 55, 60, 65), word("3.50", 80, 55, 110, 65)));
        var block = new Interpretation.PurchaseReread(120, 80, 0, crops);
        var got = Interpretation.interpretOcr(primary, pack, "en-US", block);
        check(got.applied() && got.annotations().contains("line_items") && got.annotations().contains("3.50"), "balanced purchase applied");
        check(Arrays.equals(got.sourceIds(), new int[]{3,4,5,6,0,7,8,9,2}), "projected IDs");
        check(Arrays.equals(got.displacedIds(), new int[]{1}), "displaced source");
        crops.set(6, word("4.50", 80, 55, 110, 65));
        var rejected = Interpretation.interpretOcr(primary, pack, "en-US", block);
        var original = Interpretation.interpretOcr(primary, pack, "en-US", null);
        check(!rejected.applied() && rejected.annotations().equals(original.annotations()), "fallback annotations");
        check(Arrays.equals(rejected.sourceIds(), new int[]{0,1,2}), "fallback original IDs");
    }

    public static void main(String[] a) throws Exception {
        Thread t = new Thread(null, () -> {
            run("interpret normalized OCR and bounded purchase rereads", EngineTest::interpretOcr);
            run("the adapters give identical JSON and HTML", EngineTest::adapters);
            run("a 512-byte async source equals the in-memory run", EngineTest::async512);
            run("every PDF fixture is the same in memory and async", EngineTest::everyPdfFixture);
            run("encryption errors are distinct and a password opens what it opens", EngineTest::encryption);
            run("limits: input-bytes against the size, pages, pixels", EngineTest::limits);
            run("a source that gives fewer bytes than its size is source-changed", EngineTest::liar);
            run("what is not implemented or not readable is refused by name", EngineTest::refused);
            run("intake takes any number of inputs and reads no pixels", EngineTest::intake);
            run("record and replay", EngineTest::recordReplay);
            run("the Model can be walked", EngineTest::walk);
            run("the Model is readable from many threads", EngineTest::manyThreads);
            run("the Model can fork independent scalar-span marks", EngineTest::modelMarks);
            run("an image becomes pages (and async)", EngineTest::images);
            run("an image records its pixels and replays without a codec", EngineTest::imageRecordReplay);
            run("an OCR port reads an image and a scanned page; the transcript replays without it", EngineTest::ocrPort);
            run("assets", EngineTest::assets);
            run("decode-img: the host's codecs, the embedder's, and the payload", EngineTest::decodeImg);
            run("the engine registry: registration, routing, unread-never-blank, answers held to what was registered", EngineTest::engineRegistry);
            run("async and remote adapters: completion, timeout, cancel, a remote adapter and its replay with the server down", EngineTest::asyncAdapters);
            run("the packs: hook decisions, verified bytes, the app's download, events, engines() and prepare()", EngineTest::packSurface);
            run("the packs: the hook's files and URLs, the default downloader, the status of each pack, revisions pruned", EngineTest::packHosting);
            run("the Renderer port's fulfiller", EngineTest::renderPort);
            run("parallel: the serial Model and transcript, and the OCR of a multi-page scan overlapped", EngineTest::parallelModel);
            run("parallel: a renderer and an OCR port are called as often as in a serial run", EngineTest::parallelPorts);
            run("parallel: the limit overrides are in force on the workers and only there", EngineTest::parallelLimits);
            run("parallel: a port that panics is the conversion's error as in a serial run", EngineTest::parallelPanic);
        }, "engine-test", 1L << 30);
        t.start();
        t.join();
        System.out.println(failures == 0 ? "EngineTest: all passed" : "EngineTest: " + failures + " failed");
        System.exit(failures == 0 ? 0 : 1);
    }
}
