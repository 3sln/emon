package main

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"time"

	emon "github.com/3sln/emon/go"
	"github.com/3sln/emon/go/port"
)

// cloudOCR is a remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own.
type cloudOCR struct {
	url    string
	client *http.Client
}

func (c *cloudOCR) Info() emon.AdapterInfo {
	return emon.AdapterInfo{
		Name: "tesseract", Engine: 1, // answers as the Tesseract role of kin's engine table
		Caps:  emon.ReadingCaps(), // what its answers declare: an answer is held to it
		Flags: emon.AdapterRemote | emon.AdapterThreadsafe,
		// the transcript records who read the page, so a replay is the same bytes with no network
		Observed: "cloud-ocr 2.1",
		Producer: [][2]string{{"engine", "cloud-ocr"}, {"service", "cloud-ocr 2.1"}},
	}
}

func (c *cloudOCR) Close() {}

// Start returns at once; the reading arrives on the channel. ctx ends at the timeout (engines.SetTimeout) or a cancel, and so does the HTTP call.
func (c *cloudOCR) Start(ctx context.Context, req port.PlanRequest, bm port.PlanBitmaps, keepBinary bool) <-chan emon.Reading {
	out := make(chan emon.Reading, 1) // buffered: an answer that comes after the registry gave up is dropped
	img := emon.RequestBitmap(req, bm)
	go func() {
		hr, _ := http.NewRequestWithContext(ctx, "POST", c.url, strings.NewReader(string(img.D)))
		hr.Header.Set("X-Width", fmt.Sprint(img.W))
		hr.Header.Set("X-Height", fmt.Sprint(img.H))
		resp, err := c.client.Do(hr)
		if err != nil { // unread, never blank: a page the service could not read has no text
			out <- emon.Reading{Status: emon.AdapterFailed, Reason: "remote-unreachable"}
			return
		}
		defer resp.Body.Close()
		var body struct{ Lines [][]emon.ReadWord }
		if resp.StatusCode != 200 || json.NewDecoder(resp.Body).Decode(&body) != nil {
			out <- emon.Reading{Status: emon.AdapterFailed, Reason: fmt.Sprintf("remote-status-%d", resp.StatusCode)}
			return
		}
		out <- emon.LinesReading(req, body.Lines)
	}()
	return out
}

func main() {
	// a fake OCR service on the loopback, standing in for the cloud
	service := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		fmt.Fprint(w, `{"Lines":[[{"Text":"Hello","X":2,"Y":4,"W":20,"H":8,"Conf":900},{"Text":"remote","X":24,"Y":4,"W":20,"H":8,"Conf":880}]]}`)
	}))
	defer service.Close()

	engines := emon.NewEngines()
	engines.AllowRemote(true)            // pixels leave the device: the app says so first
	engines.SetTimeout(10 * time.Second) // kin's ocr.timeout-ms
	if err := engines.AddAsync(&cloudOCR{url: service.URL, client: service.Client()}); err != nil {
		panic(err)
	}
	defer engines.Close()
	config := emon.DefaultConfig()
	config.Ocr = engines
	engine := emon.NewEngine(config)

	page, _ := base64.StdEncoding.DecodeString("iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==")
	model, transcript, err := engine.Record([]emon.Input{emon.BytesInput(page)}, emon.DefaultOptions())
	if err != nil {
		panic(err)
	}
	if !strings.Contains(model.ToJSON(emon.JSONOptions{}), "Hello remote") {
		panic("the service was not read")
	}

	// the transcript names the service; a replay needs no adapter and no network
	service.Close()
	replayed, err := emon.NewEngine(emon.DefaultConfig()).Replay([]emon.Input{emon.BytesInput(page)}, emon.DefaultOptions(), transcript)
	if err != nil || replayed.ToJSON(emon.JSONOptions{}) != model.ToJSON(emon.JSONOptions{}) {
		panic("the replay differs")
	}
	fmt.Println("read by", transcript.Producer, "and replayed with the service down")
}
