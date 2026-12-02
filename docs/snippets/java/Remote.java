import com.sun.net.httpserver.HttpServer;
import emon.Planrun;
import emon.Port;
import emon.api.*;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;

public class Remote {
    /** A remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own. */
    static final class CloudOcr implements OcrEngines.AsyncAdapter {
        final HttpClient client = HttpClient.newHttpClient();
        final String url;

        CloudOcr(String url) {
            this.url = url;
        }

        public OcrEngines.AdapterInfo info() {
            OcrEngines.AdapterInfo i = new OcrEngines.AdapterInfo();
            i.name = "tesseract";
            i.engine = 1; // answers as the Tesseract role of kin's engine table
            i.caps = Readings.caps(); // what its answers declare: an answer is held to it
            i.flags = OcrEngines.REMOTE | OcrEngines.THREADSAFE;
            // the transcript records who read the page, so a replay is the same bytes with no network
            i.observed = "cloud-ocr 2.1";
            i.producer.add(new String[] {"engine", "cloud-ocr"});
            i.producer.add(new String[] {"service", "cloud-ocr 2.1"});
            return i;
        }

        // start returns at once; the future completes with the reading. The registry cancels it at the timeout (engines.setTimeout) or on cancel(), and then the HTTP call ends too.
        public CompletableFuture<OcrEngines.Reading> start(Planrun.Request req, Map<Integer, Port.Bitmap> bitmaps, boolean keepBinary) {
            Port.Bitmap img = Readings.bitmap(req, bitmaps);
            HttpRequest hr = HttpRequest.newBuilder(URI.create(url)).header("X-Width", "" + img.w).header("X-Height", "" + img.h)
                .POST(HttpRequest.BodyPublishers.ofByteArray(img.d)).build();
            CompletableFuture<HttpResponse<String>> call = client.sendAsync(hr, HttpResponse.BodyHandlers.ofString());
            CompletableFuture<OcrEngines.Reading> out = new CompletableFuture<>();
            call.whenComplete((resp, err) -> {
                if (err != null || resp.statusCode() != 200) { // unread, never blank: a page the service could not read has no text
                    OcrEngines.Reading r = new OcrEngines.Reading();
                    r.status = OcrEngines.FAILED;
                    r.reason = err != null ? "remote-unreachable" : "remote-status-" + resp.statusCode();
                    out.complete(r);
                    return;
                }
                // the service answers one line, `text,x,y,w,h,conf` for each word, `;` between words
                List<Readings.Word> line = new ArrayList<>();
                for (String w : resp.body().split(";")) {
                    String[] f = w.split(",");
                    line.add(new Readings.Word(f[0], Integer.parseInt(f[1]), Integer.parseInt(f[2]), Integer.parseInt(f[3]), Integer.parseInt(f[4]), Integer.parseInt(f[5])));
                }
                out.complete(Readings.lines(req, List.of(line)));
            });
            out.whenComplete((r, t) -> {
                if (out.isCancelled()) {
                    call.cancel(true);
                }
            });
            return out;
        }

        public void close() {}
    }

    public static void main(String[] args) throws Exception {
        // a fake OCR service on the loopback, standing in for the cloud
        HttpServer service = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
        service.createContext("/ocr", x -> {
            x.getRequestBody().readAllBytes();
            byte[] body = "Hello,2,4,20,8,900;remote,24,4,20,8,880".getBytes(StandardCharsets.UTF_8);
            x.sendResponseHeaders(200, body.length);
            x.getResponseBody().write(body);
            x.close();
        });
        service.start();

        OcrEngines engines = new OcrEngines();
        engines.allowRemote(true); // pixels leave the device: the app says so first
        engines.setTimeout(10_000); // kin's ocr.timeout-ms
        engines.addAsync(new CloudOcr("http://127.0.0.1:" + service.getAddress().getPort() + "/ocr"));
        Options.Config config = Options.Config.defaults();
        config.ocr = engines;
        byte[] page = Base64.getDecoder().decode("iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==");
        Engine.Converted read = new Engine(config).record(List.of(Input.bytes(page)), Options.defaults());
        if (!read.model.toJson(new Options.Json()).contains("Hello remote")) {
            throw new IllegalStateException("the service was not read");
        }

        // the transcript names the service; a replay needs no adapter and no network
        service.stop(0);
        Model replayed = new Engine(Options.Config.defaults()).replay(List.of(Input.bytes(page)), Options.defaults(), read.transcript);
        if (!replayed.toJson(new Options.Json()).equals(read.model.toJson(new Options.Json()))) {
            throw new IllegalStateException("the replay differs");
        }
        System.out.println("read by " + read.transcript.producer.size() + " producer pairs and replayed with the service down");
        engines.close();
    }
}
