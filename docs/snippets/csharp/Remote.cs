using System;
using System.Collections.Generic;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using emon.Api;

// a fake OCR service on the loopback, standing in for the cloud
int free;
using (var probe = new TcpListener(IPAddress.Loopback, 0)) { probe.Start(); free = ((IPEndPoint) probe.LocalEndpoint).Port; probe.Stop(); }
var service = new HttpListener();
service.Prefixes.Add($"http://127.0.0.1:{free}/ocr/");
service.Start();
_ = Task.Run(() => {
    try {
        while (true) {
            var ctx = service.GetContext();
            byte[] body = Encoding.UTF8.GetBytes("Hello,2,4,20,8,900;remote,24,4,20,8,880"); // text,x,y,w,h,conf; between words
            ctx.Response.OutputStream.Write(body, 0, body.Length);
            ctx.Response.Close();
        }
    } catch (Exception) { /* the listener was stopped */ }
});

using var engines = new OcrEngines();
engines.AllowRemote(true);  // pixels leave the device: the app says so first
engines.SetTimeout(10000);  // kin's ocr.timeout-ms
engines.AddAsync(new CloudOcr($"http://127.0.0.1:{free}/ocr/"));
var config = Options.Config.Defaults();
config.Ocr = engines;
byte[] page = Convert.FromBase64String("iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==");
var read = new Engine(config).Record(new List<Input> { Input.Bytes(page) }, Options.Defaults());
if (!read.Model.ToJson(new Options.Json()).Contains("Hello remote")) throw new InvalidOperationException("the service was not read");

// the transcript names the service; a replay needs no adapter and no network
service.Stop();
var replayed = new Engine(Options.Config.Defaults()).Replay(new List<Input> { Input.Bytes(page) }, Options.Defaults(), read.Transcript);
if (replayed.ToJson(new Options.Json()) != read.Model.ToJson(new Options.Json())) throw new InvalidOperationException("the replay differs");
Console.WriteLine($"read by {read.Transcript.Producer.Count} producer pairs and replayed with the service down");

/// <summary>A remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own.</summary>
sealed class CloudOcr : IAsyncAdapter {
    readonly HttpClient client = new HttpClient();
    readonly string url;
    public CloudOcr(string url) { this.url = url; }

    public AdapterInfo Info() {
        var i = new AdapterInfo {
            Name = "tesseract", Engine = 1, // answers as the Tesseract role of kin's engine table
            Caps = Readings.Caps(),         // what its answers declare: an answer is held to it
            Flags = IAdapter.Remote | IAdapter.Threadsafe,
            Observed = "cloud-ocr 2.1",     // the transcript records who read the page, so a replay is the same bytes with no network
        };
        i.Producer.Add(new[] { "engine", "cloud-ocr" });
        i.Producer.Add(new[] { "service", "cloud-ocr 2.1" });
        return i;
    }

    // ct is cancelled at the timeout (engines.SetTimeout) or on Cancel(), and so is the HTTP call.
    public async Task<Reading> StartAsync(emon.Planrun.Request req, Dictionary<int, emon.Port.Bitmap> bitmaps, bool keepBinary, CancellationToken ct) {
        emon.Port.Bitmap img = Readings.Bitmap(req, bitmaps);
        var content = new ByteArrayContent(img.D);
        content.Headers.Add("X-Width", img.W.ToString());
        content.Headers.Add("X-Height", img.H.ToString());
        HttpResponseMessage resp;
        try { resp = await client.PostAsync(url, content, ct); }
        catch (HttpRequestException) { return new Reading { Status = IAdapter.Failed, Reason = "remote-unreachable" }; } // unread, never blank
        if (!resp.IsSuccessStatusCode) return new Reading { Status = IAdapter.Failed, Reason = "remote-status-" + (int) resp.StatusCode };
        var line = new List<ReadWord>();
        foreach (string w in (await resp.Content.ReadAsStringAsync(ct)).Split(';')) {
            string[] f = w.Split(',');
            line.Add(new ReadWord(f[0], int.Parse(f[1]), int.Parse(f[2]), int.Parse(f[3]), int.Parse(f[4]), int.Parse(f[5])));
        }
        return Readings.Lines(req, new[] { (IReadOnlyList<ReadWord>) line });
    }

    public void Dispose() { client.Dispose(); }
}
