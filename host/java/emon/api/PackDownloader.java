// THE DEFAULT PACK LOADER, Java host (D933; D913 keeps HTTP out of the pack machinery in `Packs.java`, which only calls a `Fetcher`). This is the turnkey layer: `OcrEngines.defaults` installs it
// unless the app set a `Fetcher` of its own (`packs().setFetcher`), and an app can build one over its own `HttpClient`: `new PackDownloader(packs, client)`.
//
// It downloads with `java.net.http` (the JDK's HTTPS stack and trust store), trying the file's URLs in priority order (`Packs.urls`: the default mirror, the GitHub release asset, then the app's
// mirrors). It reports progress as the bytes arrive and stops when asked. It checks the size and SHA-256 itself and goes on to the next URL when a mirror gives other bytes; the registry verifies
// again, writes the file atomically into the store (`<store>/<id>@<rev>/<file>`) and then deletes the older revisions of the pack. Two conversions that need the same pack download it once (the
// registry serialises fetches and the second finds the pack). Plain `http://` is accepted only for a loopback host (a mirror on the development machine); everything else must be `https://`.

package emon.api;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Duration;
import java.util.function.LongPredicate;

public final class PackDownloader implements Packs.Fetcher {
    private final Packs packs;
    private final HttpClient client;

    public PackDownloader(Packs packs) {
        this(packs, HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(20)).followRedirects(HttpClient.Redirect.NORMAL).build());
    }

    public PackDownloader(Packs packs, HttpClient client) {
        this.packs = packs;
        this.client = client;
    }

    private static boolean allowed(URI u) {
        if ("https".equals(u.getScheme())) {
            return true;
        }
        String h = u.getHost();
        return "http".equals(u.getScheme()) && h != null && (h.equals("localhost") || h.equals("127.0.0.1") || h.equals("[::1]"));
    }

    @Override
    public byte[] fetch(String pack, String file, long bytes, LongPredicate progress) throws Exception {
        Exception last = new IllegalStateException("no pack mirrors configured");
        for (String raw : packs.urls(pack, file)) {
            URI u = URI.create(raw);
            if (!allowed(u)) {
                last = new IllegalStateException(raw + ": only https URLs are fetched");
                continue;
            }
            packs.noteMirror(pack, raw);
            try {
                byte[] b = get(u, bytes, packs.pinnedSha(pack, file), progress);
                if (b != null) {
                    return b;
                }
                last = new IllegalStateException(raw + ": gave other bytes than the catalogue pins");
            } catch (java.util.concurrent.CancellationException e) {
                throw e;
            } catch (Exception e) {
                last = new IllegalStateException(raw + ": " + e.getMessage());
            }
        }
        throw last;
    }

    /** The bytes if they are the file's size and SHA-256, else null. */
    private byte[] get(URI u, long size, byte[] pinned, LongPredicate progress) throws Exception {
        HttpResponse<InputStream> res = client.send(HttpRequest.newBuilder(u).GET().build(), HttpResponse.BodyHandlers.ofInputStream());
        try (InputStream in = res.body()) {
            if (res.statusCode() != 200) {
                throw new IllegalStateException("answered " + res.statusCode());
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream((int) Math.min(size, 1 << 28));
            byte[] chunk = new byte[64 << 10];
            int n;
            while ((n = in.read(chunk)) > 0) {
                out.write(chunk, 0, n);
                if (out.size() > size) {
                    throw new IllegalStateException("gave more bytes than the catalogue's size");
                }
                if (progress.test(out.size())) {
                    throw new java.util.concurrent.CancellationException("cancelled");
                }
            }
            byte[] b = out.toByteArray();
            return b.length == size && java.util.Arrays.equals(Packs.sha256(b), pinned) ? b : null;
        }
    }
}
