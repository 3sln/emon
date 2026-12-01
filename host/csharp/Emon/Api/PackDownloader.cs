// THE DEFAULT PACK LOADER, C# host (D933; D913 keeps HTTP out of the pack machinery in `Packs.cs`, which only calls a `PackFetcher`). This is the turnkey layer: `OcrEngines.Defaults` installs it unless the
// app set a fetcher of its own (`Packs.SetFetcher`), and an app can build one over its own `HttpClient`: `new PackDownloader(packs, client).Fetch`.
//
// It downloads with `System.Net.Http` (the platform's HTTPS stack and trust store), trying the file's URLs in priority order (`Packs.Urls`: the default mirror, the GitHub release asset, then the app's
// mirrors). It reports progress as the bytes arrive and stops when asked. It checks the size and SHA-256 itself and goes on to the next URL when a mirror gives other bytes; the registry verifies again,
// writes the file atomically into the store (`<store>/<id>@<rev>/<file>`) and then deletes the older revisions of the pack. Two conversions that need the same pack download it once (the registry
// serialises fetches and the second finds the pack). Plain `http://` is accepted only for a loopback host (a mirror on the development machine); everything else must be `https://`.

namespace emon.Api;

using System;
using System.IO;
using System.Net.Http;

public sealed class PackDownloader {
    private readonly Packs packs;
    private readonly HttpClient client;

    public PackDownloader(Packs packs, HttpClient client = null) {
        this.packs = packs;
        this.client = client ?? new HttpClient(new SocketsHttpHandler { ConnectTimeout = TimeSpan.FromSeconds(20) }) { Timeout = System.Threading.Timeout.InfiniteTimeSpan };
    }

    private static bool Allowed(Uri u) {
        return u.Scheme == "https" || (u.Scheme == "http" && u.IsLoopback);
    }

    /// <summary>A <see cref="PackFetcher"/>: the bytes of one file of a pack, from the first of its URLs that gives the catalogue's bytes.</summary>
    public byte[] Fetch(PackInfo pack, PackFile file, Func<long, bool> progress) {
        string last = "no pack mirrors configured";
        foreach (string raw in packs.Urls(pack, file)) {
            if (!Uri.TryCreate(raw, UriKind.Absolute, out Uri u) || !Allowed(u)) {
                last = $"{raw}: only https URLs are fetched";
                continue;
            }
            packs.NoteMirror(pack, raw);
            try {
                byte[] b = Get(u, file, progress);
                if (b != null) return b;
                last = $"{raw}: gave other bytes than the catalogue pins";
            } catch (OperationCanceledException) {
                throw;
            } catch (Exception e) {
                last = $"{raw}: {e.Message}";
            }
        }
        throw new InvalidOperationException(last);
    }

    private byte[] Get(Uri u, PackFile file, Func<long, bool> progress) {
        using var res = client.Send(new HttpRequestMessage(HttpMethod.Get, u), HttpCompletionOption.ResponseHeadersRead);
        if ((int) res.StatusCode != 200) throw new InvalidOperationException($"answered {(int) res.StatusCode}");
        using Stream s = res.Content.ReadAsStream();
        var buf = new MemoryStream((int) Math.Min(file.Bytes, 1L << 28));
        var chunk = new byte[64 << 10];
        int n;
        while ((n = s.Read(chunk, 0, chunk.Length)) > 0) {
            buf.Write(chunk, 0, n);
            if (buf.Length > file.Bytes) throw new InvalidOperationException("gave more bytes than the catalogue's size");
            if (progress(buf.Length)) throw new OperationCanceledException("cancelled");
        }
        byte[] b = buf.ToArray();
        return file.Matches(b) ? b : null;
    }
}
