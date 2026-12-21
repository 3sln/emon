// Async and remote adapters (DEVLOG D935): an adapter that answers later through a channel, a request that times out or is cancelled (unread, never blank, with the reason noted),
// and a remote adapter, app code that calls a service (here a fake HTTP OCR server on the loopback), whose transcript replays byte for byte with the server gone.
package emon

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"emon/planrun"
	"emon/port"
)

// laterAdapter answers after `delay`, unless its context ends first (then it says so, as an adapter that passes its context on would).
type laterAdapter struct {
	info    AdapterInfo
	delay   time.Duration
	reading Reading
	started chan struct{}
	closed  bool
}

func (a *laterAdapter) Info() AdapterInfo { return a.info }
func (a *laterAdapter) Close()            { a.closed = true }
func (a *laterAdapter) Start(ctx context.Context, req port.PlanRequest, bm port.PlanBitmaps, keep bool) <-chan Reading {
	out := make(chan Reading, 1)
	if a.started != nil {
		a.started <- struct{}{}
	}
	go func() {
		select {
		case <-time.After(a.delay):
			out <- a.reading
		case <-ctx.Done():
			out <- Reading{Status: AdapterFailed, Reason: ctx.Err().Error()}
		}
	}()
	return out
}

func TestAnAsyncAdapterCompletesLater(t *testing.T) {
	req, bm := ocrRequest(5)
	info := tessInfo()
	info.Caps = ReadingCaps()
	a := &laterAdapter{info: info, delay: 20 * time.Millisecond, reading: LinesReading(req, [][]ReadWord{{{Text: "Hello", X: 0, Y: 0, W: 3, H: 2, Conf: 900}}})}
	e := NewEngines()
	if err := e.AddAsync(a); err != nil {
		t.Fatal(err)
	}
	if d := e.Describe(); len(d) != 1 || d[0].Flags&AdapterAsync == 0 {
		t.Fatalf("the registry does not say it is async: %+v", d)
	}
	ans, err := e.Fulfil(req, bm, false)
	if err != nil || len(ans.Rec) <= 4 || ans.Rec[3] != 0 {
		t.Fatalf("an async answer: %v %v", ans.Rec, err)
	}
	// an async adapter is held to the same rules: another request's id is invalid
	bad := &laterAdapter{info: info, reading: Reading{Rec: []int32{8, 3, 99, 0, 0, 0, 0, 0}}}
	e2 := NewEngines()
	if err := e2.AddAsync(bad); err != nil {
		t.Fatal(err)
	}
	if _, err := e2.Fulfil(req, bm, false); err == nil || !strings.HasPrefix(err.Error(), "ocr-adapter-invalid") {
		t.Fatalf("an invalid async answer: %v", err)
	}
	// a flag that disagrees with the kind of adapter is refused by name, both ways
	if err := NewEngines().Add(&stubAdapter{info: AdapterInfo{Name: "t", Engine: 1, Flags: AdapterAsync}}); err == nil || !strings.HasPrefix(err.Error(), "adapter-abi-unsupported") {
		t.Fatalf("a sync adapter that says it is async: %v", err)
	}
	// the same refusals as any adapter: remote without AllowRemote, and the engine table
	r := &laterAdapter{info: AdapterInfo{Name: "cloud", Engine: 1, Flags: AdapterRemote}}
	if err := NewEngines().AddAsync(r); err == nil || !strings.HasPrefix(err.Error(), "adapter-remote-refused") || !r.closed {
		t.Fatalf("a remote async adapter without AllowRemote: %v", err)
	}
	if err := NewEngines().AddAsync(&laterAdapter{info: AdapterInfo{Name: "x", Engine: 99}}); err == nil || !strings.HasPrefix(err.Error(), "adapter-engine-unknown") {
		t.Fatalf("an engine the table does not know: %v", err)
	}
}

func TestAnAsyncAdapterThatIsTooSlowLeavesThePageUnread(t *testing.T) {
	req, bm := ocrRequest(5)
	a := &laterAdapter{info: tessInfo(), delay: time.Minute}
	e := NewEngines()
	e.SetTimeout(30 * time.Millisecond)
	if err := e.AddAsync(a); err != nil {
		t.Fatal(err)
	}
	t0 := time.Now()
	ans, err := e.Fulfil(req, bm, false)
	if err != nil || len(ans.Rec) != 4 || ans.Rec[3] == 0 {
		t.Fatalf("a timeout is unread, never blank: %v %v", ans.Rec, err)
	}
	if time.Since(t0) > 10*time.Second {
		t.Fatal("the timeout did not end the wait")
	}
	if n := e.Notes(); len(n) != 1 || n[0] != "tesseract: failed timeout" {
		t.Fatalf("notes %v", n)
	}
}

func TestAnAsyncRequestCanBeCancelled(t *testing.T) {
	req, bm := ocrRequest(5)
	ai := tessInfo()
	ai.Caps = ReadingCaps()
	a := &laterAdapter{info: ai, delay: time.Minute, started: make(chan struct{}, 1)}
	e := NewEngines()
	if err := e.AddAsync(a); err != nil {
		t.Fatal(err)
	}
	done := make(chan port.PlanAnswer, 1)
	go func() { ans, _ := e.Fulfil(req, bm, false); done <- ans }()
	<-a.started
	e.Cancel()
	select {
	case ans := <-done:
		if len(ans.Rec) != 4 || ans.Rec[3] == 0 {
			t.Fatalf("a cancelled request is unread: %v", ans.Rec)
		}
	case <-time.After(10 * time.Second):
		t.Fatal("Cancel did not end the wait")
	}
	if n := e.Notes(); len(n) != 1 || n[0] != "tesseract: failed cancelled" {
		t.Fatalf("notes %v", n)
	}
	// a later request is not affected, and Close cancels what is still waiting
	a.delay = 0
	a.reading = LinesReading(req, nil)
	if ans, err := e.Fulfil(req, bm, false); err != nil || ans.Rec[3] != 0 {
		t.Fatalf("after Cancel: %v %v", ans.Rec, err)
	}
	a.delay = time.Minute
	go func() { ans, _ := e.Fulfil(req, bm, false); done <- ans }()
	<-a.started
	e.Close()
	if ans := <-done; len(ans.Rec) != 4 {
		t.Fatalf("Close did not cancel: %v", ans.Rec)
	}
}

// cloudOcr is a remote adapter: app code that posts the pixels to a service and reads its words back. This package does no HTTP of its own.
type cloudOcr struct {
	url    string
	client *http.Client
}

func (c *cloudOcr) Info() AdapterInfo {
	return AdapterInfo{Name: "tesseract", Engine: 1, Caps: ReadingCaps(), Flags: AdapterRemote | AdapterThreadsafe, Observed: "cloud-ocr 2.1",
		Producer: [][2]string{{"engine", "cloud-ocr"}, {"service", "cloud-ocr 2.1"}}}
}
func (c *cloudOcr) Close() {}
func (c *cloudOcr) Start(ctx context.Context, req port.PlanRequest, bm port.PlanBitmaps, keep bool) <-chan Reading {
	out := make(chan Reading, 1)
	b := RequestBitmap(req, bm)
	go func() {
		hr, err := http.NewRequestWithContext(ctx, "POST", c.url, strings.NewReader(string(b.D)))
		if err != nil {
			out <- Reading{Status: AdapterFailed, Reason: err.Error()}
			return
		}
		hr.Header.Set("X-Width", fmt.Sprint(b.W))
		hr.Header.Set("X-Height", fmt.Sprint(b.H))
		resp, err := c.client.Do(hr)
		if err != nil {
			out <- Reading{Status: AdapterFailed, Reason: "remote-unreachable"}
			return
		}
		defer resp.Body.Close()
		var body struct{ Lines [][]ReadWord }
		if resp.StatusCode != 200 || json.NewDecoder(resp.Body).Decode(&body) != nil {
			out <- Reading{Status: AdapterFailed, Reason: fmt.Sprintf("remote-status-%d", resp.StatusCode)}
			return
		}
		out <- LinesReading(req, body.Lines)
	}()
	return out
}

func TestARemoteAdapterAndItsTranscriptReplaysWithTheServerGone(t *testing.T) {
	hits := 0
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		hits++
		fmt.Fprint(w, `{"Lines":[[{"Text":"Hello","X":2,"Y":4,"W":20,"H":8,"Conf":900},{"Text":"remote","X":24,"Y":4,"W":20,"H":8,"Conf":880}],[],[{"Text":"Second","X":2,"Y":20,"W":26,"H":8,"Conf":915}]]}`)
	}))
	engines := NewEngines()
	engines.AllowRemote(true)
	if err := engines.AddAsync(&cloudOcr{url: srv.URL, client: srv.Client()}); err != nil {
		t.Fatal(err)
	}
	c := DefaultConfig()
	c.Ocr = engines
	in := imageFx(t, "png-phys300.png")
	m, tr, err := NewEngine(c).Record(one(BytesInput(in)), DefaultOptions())
	m = must(t, m, err)
	if hits == 0 || !strings.Contains(js(m), "Hello remote") || !strings.Contains(js(m), "Second") {
		t.Fatalf("the service was not read (hits %d): %s", hits, js(m))
	}
	prod := fmt.Sprint(tr.Producer)
	if !strings.Contains(prod, "cloud-ocr 2.1") {
		t.Fatalf("the transcript does not record the adapter's identity: %v", tr.Producer)
	}
	files := map[string][]byte{}
	for _, f := range tr.ToFiles() {
		files[f.Name] = f.Bytes
	}
	if !strings.Contains(string(files["transcript.edn"]), `"service" "cloud-ocr 2.1"`) && !strings.Contains(string(files["transcript.edn"]), `:service "cloud-ocr 2.1"`) {
		t.Fatalf("the transcript file does not say which service read it: %s", files["transcript.edn"])
	}
	// the server is gone: the replay has no network and no adapter, and gives the same bundle
	srv.Close()
	hitsBefore := hits
	t2, err := planrun.TranscriptFromFiles(files)
	if err != nil {
		t.Fatal(err)
	}
	r, err := NewEngine(DefaultConfig()).Replay(one(BytesInput(in)), DefaultOptions(), t2)
	r = must(t, r, err)
	if js(r) != js(m) || r.ToHTML(DefaultHTMLOptions()) != m.ToHTML(DefaultHTMLOptions()) || hits != hitsBefore {
		t.Fatal("the replay differs from the recording, or reached the service")
	}
	// with the server down, a live conversion is unread (never blank), not an error and not a blank page
	m3, err := NewEngine(c).Convert(one(BytesInput(in)), DefaultOptions())
	if js(must(t, m3, err)) == js(m) || strings.Contains(js(m3), "Hello") {
		t.Fatal("a conversion with the service down read something")
	}
	if n := engines.Notes(); len(n) == 0 || !strings.Contains(n[len(n)-1], "remote-unreachable") {
		t.Fatalf("notes %v", n)
	}
	engines.Close()
}
