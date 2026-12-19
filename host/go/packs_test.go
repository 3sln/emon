// The packs' laws, Go host (DEVLOG D925 "Not done" (1), D896, D913): the hook's four decisions under each mode, never and offline winning over the hook, every pack verified
// before an adapter reads, the progress stream and cancel, the app's fetcher (no HTTP in the library), `State` (engines()) and `Prepare`. In-process adapters; the real
// English model (`.cache/native/dl/eng.traineddata`) where this machine has it.
package emon

import (
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"emon/port"
)

// engData is the real tess-fast-eng model, or nil where this machine has none.
func engData(t *testing.T) []byte {
	dir, _ := os.Getwd()
	for i := 0; i < 8; i++ {
		if b, err := os.ReadFile(filepath.Join(dir, ".cache", "native", "dl", "eng.traineddata")); err == nil {
			return b
		}
		if b, err := os.ReadFile(filepath.Join(dir, "..", "native", "dl", "eng.traineddata")); err == nil {
			return b
		}
		dir = filepath.Dir(dir)
	}
	return nil
}

// packEngines is a registry with one in-process Tesseract adapter that reads with the recognizer pack, a fresh store and a clean environment.
func packEngines(t *testing.T, mode string) (*Engines, *stubAdapter, string) {
	t.Setenv("EMON_OFFLINE", "")
	t.Setenv("EMON_MODELS", "")
	store := t.TempDir()
	e := NewEngines()
	if err := e.Packs().SetStore(store); err != nil {
		t.Fatal(err)
	}
	if err := e.Packs().SetMode(mode); err != nil {
		t.Fatal(err)
	}
	a := &stubAdapter{info: AdapterInfo{Name: "tesseract", Engine: 1, Needs: 1, Flags: AdapterThreadsafe, Producer: [][2]string{{"engine", "tesseract"}}}, reading: Reading{Status: AdapterFailed, Reason: "stub"}}
	if err := e.Add(a); err != nil {
		t.Fatal(err)
	}
	return e, a, store
}

func convert(e *Engines) (port.PlanAnswer, error) {
	req, bm := ocrRequest(5)
	return e.Fulfil(req, bm, false)
}

func notesText(e *Engines) string { return strings.Join(e.Notes(), "\n") }

func TestPacksNeverAndOfflineWinOverTheHook(t *testing.T) {
	e, a, _ := packEngines(t, "never")
	asked := 0
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { asked++; return PackDecision{Action: PackFetch} })
	if ans, err := convert(e); err != nil || len(ans.Rec) != 4 {
		t.Fatalf("%v %v", ans.Rec, err)
	}
	if asked != 0 || a.reads != 0 || !strings.Contains(notesText(e), "pack-missing:tess-fast-eng") {
		t.Fatalf("never: asked %d reads %d", asked, a.reads)
	}
	e, a, _ = packEngines(t, "auto")
	t.Setenv("EMON_OFFLINE", "1")
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { asked++; return PackDecision{Action: PackFetch} })
	convert(e)
	if asked != 0 || a.reads != 0 || !strings.Contains(notesText(e), "pack-missing:tess-fast-eng") {
		t.Fatalf("offline: asked %d reads %d", asked, a.reads)
	}
}

func TestPacksDeclineLeavesThePageUnread(t *testing.T) {
	e, a, _ := packEngines(t, "cache")
	var got PackRequest
	e.Packs().OnPackNeeded(func(r PackRequest) PackDecision { got = r; return PackDecision{Action: PackDecline} })
	ans, _ := convert(e)
	if len(ans.Rec) != 4 || a.reads != 0 || !strings.Contains(notesText(e), "pack-missing:tess-fast-eng") {
		t.Fatalf("decline: %v reads %d", ans.Rec, a.reads)
	}
	if got.Pack != "tess-fast-eng" || got.Engine != "tesseract" || got.Kind != "recognizer" || got.Licence != "Apache-2.0" || got.Bytes != 4113088 || got.Reason != "conversion" || got.RequestEngine != "tesseract" {
		t.Fatalf("the request the hook saw: %+v", got)
	}
}

func TestPacksFetchWithoutAFetcherIsUnavailable(t *testing.T) {
	e, a, _ := packEngines(t, "auto")
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { return PackDecision{Action: PackFetch} })
	convert(e)
	if a.reads != 0 || !strings.Contains(notesText(e), "pack-fetch-unavailable:tess-fast-eng") {
		t.Fatalf("no transport in the library: reads %d", a.reads)
	}
}

func TestPacksProvideIsVerified(t *testing.T) {
	good := engData(t)
	if good == nil {
		t.Skip("SKIP: .cache/native/dl/eng.traineddata is not on this machine")
	}
	e, a, store := packEngines(t, "cache")
	bad := append([]byte(nil), good...)
	bad[100] ^= 1
	data := bad
	// an older revision of the pack: it stays while the new one fails and goes once the new one is whole and verified
	older := filepath.Join(store, "tess-fast-eng@0")
	os.MkdirAll(older, 0o755)
	os.WriteFile(filepath.Join(older, "eng.traineddata"), []byte("an older revision"), 0o644)
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { return PackDecision{Action: PackProvide, Data: data} })
	convert(e)
	if a.reads != 0 || !strings.Contains(notesText(e), "pack-hash-mismatch:tess-fast-eng") {
		t.Fatalf("tampered bytes: reads %d", a.reads)
	}
	if _, err := os.Stat(filepath.Join(store, "tess-fast-eng@1", "eng.traineddata")); err == nil {
		t.Fatal("tampered bytes were kept")
	}
	if _, err := os.Stat(older); err != nil {
		t.Fatal("a failed download took the older revision with it")
	}
	data = good
	convert(e)
	if a.reads != 1 {
		t.Fatalf("the verified pack: reads %d (%s)", a.reads, notesText(e))
	}
	if _, err := os.Stat(filepath.Join(store, "tess-fast-eng@1", "eng.traineddata")); err != nil {
		t.Fatal("verified bytes were not kept")
	}
	if _, err := os.Stat(older); err == nil {
		t.Fatal("the older revision stayed after the new one verified")
	}
	if v, err := e.Packs().View("tesseract"); err != nil {
		t.Fatal(err)
	} else if _, err := os.Stat(filepath.Join(v, "eng.traineddata")); err != nil {
		t.Fatal("the adapter's view lacks the pack")
	}
	// present now: the hook is not asked again
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { t.Fatal("asked for a pack that is here"); return PackDecision{} })
	convert(e)
	// provided as a path
	e2, a2, _ := packEngines(t, "cache")
	src := filepath.Join(t.TempDir(), "eng.traineddata")
	os.WriteFile(src, good, 0o644)
	e2.Packs().OnPackNeeded(func(PackRequest) PackDecision { return PackDecision{Action: PackProvide, Path: src} })
	convert(e2)
	if a2.reads != 1 {
		t.Fatalf("a path: reads %d", a2.reads)
	}
}

func TestPacksFetcherEventsAndCancel(t *testing.T) {
	good := engData(t)
	if good == nil {
		t.Skip("SKIP: .cache/native/dl/eng.traineddata is not on this machine")
	}
	e, a, _ := packEngines(t, "auto")
	var kinds []PackEventKind
	var last PackEvent
	e.Packs().OnPackEvent(func(ev PackEvent) bool { kinds = append(kinds, ev.Kind); last = ev; return false })
	e.Packs().SetFetcher(func(p PackInfo, f PackFile, progress func(uint64) bool) ([]byte, error) {
		for off := uint64(0); off < f.Bytes; off += f.Bytes / 4 {
			if progress(off) {
				return nil, nil
			}
		}
		progress(f.Bytes)
		return good, nil
	})
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { return PackDecision{Action: PackFetch} })
	convert(e)
	if a.reads != 1 || len(kinds) < 3 || kinds[0] != PackEventStart || kinds[len(kinds)-1] != PackEventDone || last.Done != 4113088 || last.Total != 4113088 || last.ByApp {
		t.Fatalf("fetch: reads %d events %v last %+v", a.reads, kinds, last)
	}
	// Ensure, cancelled from the progress stream
	e, _, store := packEngines(t, "auto")
	kinds = nil
	e.Packs().OnPackEvent(func(ev PackEvent) bool { kinds = append(kinds, ev.Kind); return ev.Kind == PackEventProgress })
	e.Packs().SetFetcher(func(p PackInfo, f PackFile, progress func(uint64) bool) ([]byte, error) {
		for off := uint64(1); off < f.Bytes; off += f.Bytes / 4 {
			if progress(off) {
				return nil, nil
			}
		}
		return good, nil
	})
	err := e.Packs().Ensure("tess-fast-eng")
	if err == nil || !strings.HasPrefix(err.Error(), "pack-fetch-cancelled:tess-fast-eng") || kinds[len(kinds)-1] != PackEventCancelled {
		t.Fatalf("cancel: %v %v", err, kinds)
	}
	if _, err := os.Stat(filepath.Join(store, "tess-fast-eng")); err == nil {
		t.Fatal("a cancelled pack was kept")
	}
	// a fetcher that returns other bytes: refused, FAILED
	kinds = nil
	e.Packs().OnPackEvent(func(ev PackEvent) bool { kinds = append(kinds, ev.Kind); return false })
	e.Packs().SetFetcher(func(PackInfo, PackFile, func(uint64) bool) ([]byte, error) { return []byte("not a model"), nil })
	if err := e.Packs().Ensure("tess-fast-eng"); err == nil || !strings.HasPrefix(err.Error(), "pack-hash-mismatch") || kinds[len(kinds)-1] != PackEventFailed {
		t.Fatalf("a bad download: %v %v", err, kinds)
	}
	// Ensure by the app is flagged ByApp, and needs a mode that fetches
	e.Packs().SetMode("cache")
	if err := e.Packs().Ensure("tess-fast-eng"); err == nil {
		t.Fatal("Ensure fetched in mode cache")
	}
}

func TestPacksSubstituteRules(t *testing.T) {
	e, a, _ := packEngines(t, "cache")
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision { return PackDecision{Action: PackSubstitute, Engine: "ppocr"} })
	convert(e)
	if a.reads != 0 || !strings.Contains(notesText(e), "pack-substitute-differs:ppocr") {
		t.Fatalf("another OIL engine: reads %d", a.reads)
	}
	// the same OIL engine, another adapter of it
	second := &stubAdapter{info: a.info, reading: Reading{Status: AdapterFailed, Reason: "second"}}
	if err := e.Add(second); err != nil {
		t.Fatal(err)
	}
	// the substitute is asked about the pack in its turn (the pack is still missing): here it provides it
	good := engData(t)
	if good == nil {
		return
	}
	calls := 0
	e.Packs().OnPackNeeded(func(PackRequest) PackDecision {
		calls++
		if calls == 1 {
			return PackDecision{Action: PackSubstitute, Engine: "tesseract"}
		}
		return PackDecision{Action: PackProvide, Data: good}
	})
	convert(e)
	if calls != 2 || a.reads != 0 || second.reads != 1 {
		t.Fatalf("the substitute: calls %d first %d second %d", calls, a.reads, second.reads)
	}
}

func TestPacksStateAndPrepare(t *testing.T) {
	e, _, _ := packEngines(t, "never")
	var st struct {
		Platform string `json:"platform"`
		Mode     string `json:"mode"`
		Engines  []struct {
			Name       string `json:"name"`
			State      string `json:"state"`
			Registered bool   `json:"registered"`
			Reason     string `json:"reason"`
			Needs      []struct {
				ID        string `json:"id"`
				Installed bool   `json:"installed"`
			} `json:"needs"`
		} `json:"engines"`
	}
	if err := json.Unmarshal([]byte(e.State()), &st); err != nil {
		t.Fatalf("State is not JSON: %v", err)
	}
	if st.Mode != "never" || st.Platform == "" {
		t.Fatalf("%+v", st)
	}
	by := map[string]int{}
	for i, en := range st.Engines {
		by[en.Name] = i
	}
	tess := st.Engines[by["tesseract"]]
	if !tess.Registered || tess.State != "unavailable" || !strings.Contains(tess.Reason, "pack") || len(tess.Needs) == 0 || tess.Needs[0].Installed {
		t.Fatalf("a registered engine whose pack is missing under never: %+v", tess)
	}
	if pp, ok := by["ppocr"]; ok && (st.Engines[pp].Registered || st.Engines[pp].State != "unavailable") {
		t.Fatalf("ppocr is not registered: %+v", st.Engines[pp])
	}
	e.Packs().SetMode("auto")
	if err := json.Unmarshal([]byte(e.State()), &st); err != nil || st.Engines[by["tesseract"]].State != "downloadable" {
		t.Fatalf("auto: %v %+v", err, st.Engines[by["tesseract"]])
	}
	var pr struct {
		Verdict string `json:"verdict"`
		Osd     bool   `json:"osd"`
		Missing int    `json:"missing"`
		Packs   []struct {
			ID    string `json:"id"`
			State string `json:"state"`
		} `json:"packs"`
	}
	out, err := e.Prepare(DefaultOptions())
	if err != nil || json.Unmarshal([]byte(out), &pr) != nil {
		t.Fatalf("%v %s", err, out)
	}
	if pr.Verdict != "downloadable" || !pr.Osd || pr.Missing == 0 || len(pr.Packs) == 0 {
		t.Fatalf("prepare: %s", out)
	}
	e.Packs().SetMode("never")
	if out, _ = e.Prepare(DefaultOptions()); !strings.Contains(out, `"verdict":"blocked"`) {
		t.Fatalf("never: %s", out)
	}
	if out, _ = e.Prepare(Options{Ocr: 0}); !strings.Contains(out, `"verdict":"ready"`) || !strings.Contains(out, `"packs":[]`) {
		t.Fatalf("ocr=0: %s", out)
	}
}

func TestPackHookRequestNamesEachFileWithHashSizeAndURLs(t *testing.T) {
	e, _, _ := packEngines(t, "cache")
	t.Setenv("EMON_PACKS_URL", "")
	var got []PackFileRequest
	e.Packs().OnPackNeeded(func(r PackRequest) PackDecision {
		if r.Pack == "tess-fast-eng" {
			got = r.Files
		}
		return PackDecision{Action: PackDecline}
	})
	sha := "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2"
	r2 := "https://emon-packs.3sln.com/sha256/" + sha
	gh := "https://github.com/3sln/emon/releases/download/packs/tess-fast-eng@1-eng.traineddata"
	check := func(want ...string) {
		t.Helper()
		got = nil
		convert(e)
		if len(got) != 1 || got[0].Name != "eng.traineddata" || got[0].SHA256 != sha || got[0].Bytes != 4113088 || strings.Join(got[0].URLs, " ") != strings.Join(want, " ") {
			t.Fatalf("the request's files: %+v, want %v", got, want)
		}
	}
	check(r2, gh)
	e.Packs().SetMirrors([]string{"https://cdn.example/p/", "https://x.example/{id}/{rev}/{file}?h={sha}"}, false)
	check(r2, gh, "https://cdn.example/p/sha256/"+sha, "https://x.example/tess-fast-eng/1/eng.traineddata?h="+sha)
	e.Packs().SetMirrors([]string{"https://cdn.example/p"}, true)
	check("https://cdn.example/p/sha256/" + sha)
}

func TestPruneOlderRevsKeepsNewerAndOthers(t *testing.T) {
	dir := t.TempDir()
	for _, d := range []string{"tess-fast-eng@1", "tess-fast-eng@2", "tess-fast-eng@3", "tess-fast-engx@1", "tess-osd@1", "tess-fast-eng"} {
		os.MkdirAll(filepath.Join(dir, d), 0o755)
	}
	pruneOlderRevs(dir, "tess-fast-eng", 2)
	has := func(d string) bool { _, err := os.Stat(filepath.Join(dir, d)); return err == nil }
	if has("tess-fast-eng@1") || !has("tess-fast-eng@2") || !has("tess-fast-eng@3") || !has("tess-fast-engx@1") || !has("tess-osd@1") || !has("tess-fast-eng") {
		t.Fatal("pruning removed or kept the wrong directories")
	}
}

// The default loader against a fake server: the first mirror is down or corrupt, the second serves the file; wrong bytes everywhere are an error; cancel stops it.
func TestHTTPPackFetcher(t *testing.T) {
	body := []byte(strings.Repeat("a pack file ", 5000))
	sum := sha256.Sum256(body)
	file := PackFile{Name: "x.bin", Bytes: uint64(len(body)), SHA: sum}
	info := PackInfo{ID: "test-pack", Rev: 7, Files: []PackFile{file}}
	hits := map[string]int{}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		hits[r.URL.Path]++
		switch {
		case strings.HasPrefix(r.URL.Path, "/down"):
			http.NotFound(w, r)
		case strings.HasPrefix(r.URL.Path, "/corrupt"):
			w.Write(append([]byte("x"), body[1:]...))
		default:
			w.Write(body)
		}
	}))
	defer srv.Close()
	t.Setenv("EMON_PACKS_URL", "")
	p := newPacks()
	p.SetMirrors([]string{srv.URL + "/down/{id}", srv.URL + "/corrupt/{file}", srv.URL + "/good/{id}@{rev}-{file}"}, true)
	var seen uint64
	got, err := NewHTTPPackFetcher(p, nil)(info, file, func(done uint64) bool { seen = done; return false })
	if err != nil || !file.Matches(got) || seen != file.Bytes {
		t.Fatalf("the third mirror serves it: %v (progress %d)", err, seen)
	}
	if hits["/down/test-pack"] != 1 || hits["/corrupt/x.bin"] != 1 || hits["/good/test-pack@7-x.bin"] != 1 {
		t.Fatalf("mirrors tried in order: %v", hits)
	}
	p.SetMirrors([]string{srv.URL + "/corrupt/{file}"}, true)
	if _, err := NewHTTPPackFetcher(p, nil)(info, file, func(uint64) bool { return false }); err == nil {
		t.Fatal("other bytes than the catalogue pins were accepted")
	}
	p.SetMirrors([]string{srv.URL + "/good/{file}"}, true)
	if _, err := NewHTTPPackFetcher(p, nil)(info, file, func(uint64) bool { return true }); err == nil {
		t.Fatal("cancel did not stop the download")
	}
	p.SetMirrors([]string{"http://example.invalid/{file}"}, true)
	if _, err := NewHTTPPackFetcher(p, nil)(info, file, func(uint64) bool { return false }); err == nil || !strings.Contains(err.Error(), "https") {
		t.Fatalf("plain http to a remote host: %v", err)
	}
}

// D933: the status of a pack through a fetch, a corrupt download, and bytes the app provides.
func TestPackStatusSequences(t *testing.T) {
	good := engData(t)
	if good == nil {
		t.Skip("SKIP: .cache/native/dl/eng.traineddata is not on this machine")
	}
	e, _, _ := packEngines(t, "auto")
	var seq []string
	line := func(st PackStatus) string {
		l := st.State.String()
		if st.State == PackDownloading && st.Mirror != "" {
			l += "@" + st.Mirror
		}
		if st.State == PackFailed {
			l += ":" + st.Reason + ":" + strings.ToLower(fmt.Sprint(st.WillRetry))
		}
		return l
	}
	e.Packs().OnPackStatus(func(st PackStatus) {
		if l := line(st); st.ID == "tess-fast-eng" && (len(seq) == 0 || seq[len(seq)-1] != l) {
			seq = append(seq, l)
		}
	})
	ch, stop := e.Packs().WatchStatus(64)
	defer stop()
	bytes := append([]byte(nil), good...)
	bytes[10] ^= 1
	e.Packs().SetFetcher(func(p PackInfo, f PackFile, progress func(uint64) bool) ([]byte, error) {
		e.Packs().noteMirror(p, "https://mirror.example/one")
		progress(f.Bytes / 2)
		progress(f.Bytes)
		return bytes, nil
	})
	if st, _ := e.Packs().StatusOf("tess-fast-eng"); st.State != PackMissing {
		t.Fatalf("before: %v", st.State)
	}
	if err := e.Packs().Ensure("tess-fast-eng"); err == nil {
		t.Fatal("a corrupt download was accepted")
	}
	want := "queued downloading downloading@https://mirror.example/one verifying failed:pack-hash-mismatch:tess-fast-eng:false"
	if strings.Join(seq, " ") != want {
		t.Fatalf("corrupt:\n got %v\nwant %s", seq, want)
	}
	if st, _ := e.Packs().StatusOf("tess-fast-eng"); st.State != PackFailed || e.Packs().Summary().Busy {
		t.Fatalf("a failure is failed and not busy: %+v", st)
	}
	if len(ch) == 0 {
		t.Fatal("the channel saw nothing")
	}
	// good bytes
	bytes, seq = good, nil
	if err := e.Packs().Ensure("tess-fast-eng"); err != nil {
		t.Fatal(err)
	}
	want = "queued downloading downloading@https://mirror.example/one verifying ready"
	if strings.Join(seq, " ") != want {
		t.Fatalf("good:\n got %v\nwant %s", seq, want)
	}
	if st, _ := e.Packs().StatusOf("tess-fast-eng"); st.State != PackReady || st.Done != st.Total {
		t.Fatalf("after: %+v", st)
	}
	// provided bytes pass through verifying to ready, or to failed
	for _, c := range []struct {
		data []byte
		want string
	}{{good, "verifying ready"}, {bytes[:100], "verifying failed:pack-hash-mismatch:tess-fast-eng:false"}} {
		e2, _, _ := packEngines(t, "cache")
		seq = nil
		e2.Packs().OnPackStatus(func(st PackStatus) { seq = append(seq, line(st)) })
		e2.Packs().OnPackNeeded(func(PackRequest) PackDecision { return PackDecision{Action: PackProvide, Data: c.data} })
		convert(e2)
		if strings.Join(seq, " ") != c.want {
			t.Fatalf("provided: got %v want %s", seq, c.want)
		}
	}
}
