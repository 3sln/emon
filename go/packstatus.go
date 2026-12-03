package emon

// THE STATUS OF EACH PACK, Go host (D933; the twin of `PackStatus` in `host/rust/src/packs.rs`): what an app's UI shows while packs load. A pack is missing, queued, downloading (bytes
// done of total, from which mirror), verifying, ready (at its revision) or failed (why, and whether the next request tries again). It follows the same places the pack events come
// from, so a download the library starts, one the app starts with `Ensure`, and bytes or a path the app provides (verifying, then ready or failed) all show.
//
//	st, _ := e.Packs().StatusOf("tess-fast-eng")  // a snapshot of one pack; Status() is every pack
//	sum := e.Packs().Summary()                    // sum.Busy, sum.ActiveDownloads, sum.Progress()
//	ch, stop := e.Packs().WatchStatus(16)         // a channel of changes; or OnPackStatus(func(PackStatus)) for a callback
//	e.EngineReady("tesseract")                    // an "OCR ready" indicator

import (
	"encoding/json"
)

// PackState is where a pack is.
type PackState int

const (
	PackMissing     PackState = 0
	PackQueued      PackState = 1
	PackDownloading PackState = 2
	PackVerifying   PackState = 3
	PackReady       PackState = 4
	PackFailed      PackState = 5
)

func (s PackState) String() string {
	names := []string{"missing", "queued", "downloading", "verifying", "ready", "failed"}
	if int(s) < len(names) && s >= 0 {
		return names[s]
	}
	return "missing"
}

// PackStatus is the state of one pack with its id, revision and engine.
type PackStatus struct {
	ID     string
	Rev    int32
	Engine string
	State  PackState
	// Done and Total are bytes of the whole pack
	Done  uint64
	Total uint64
	// Mirror is the URL being downloaded from (by the default loader), while downloading
	Mirror string
	// Reason is why, when failed
	Reason string
	// WillRetry: failed, and the next request that needs the pack tries again (a download that failed on the network; not a hash mismatch, a cancel or a refused provide)
	WillRetry bool
	ByApp     bool
}

// PackSummary is what a simple UI reads: is anything loading, how many downloads, how far along (bytes of the packs in flight).
type PackSummary struct {
	Busy            bool
	ActiveDownloads int
	Queued          int
	Done            uint64
	Total           uint64
}

// Progress is 0 to 1 (1 when nothing is in flight).
func (s PackSummary) Progress() float64 {
	if s.Total == 0 {
		return 1
	}
	return float64(s.Done) / float64(s.Total)
}

// OnPackStatus sets the callback for each state change of any pack (nil clears it). It is called on the goroutine that changed the state.
func (p *Packs) OnPackStatus(f func(PackStatus)) { p.mu.Lock(); p.statusCB = f; p.mu.Unlock() }

// WatchStatus is the same stream as a channel: it holds `buffer` changes and drops the oldest when the reader is slower. Call the returned function to stop.
func (p *Packs) WatchStatus(buffer int) (<-chan PackStatus, func()) {
	if buffer < 1 {
		buffer = 1
	}
	ch := make(chan PackStatus, buffer)
	p.mu.Lock()
	p.watchers = append(p.watchers, ch)
	p.mu.Unlock()
	return ch, func() {
		p.mu.Lock()
		defer p.mu.Unlock()
		for i, c := range p.watchers {
			if c == ch {
				p.watchers = append(p.watchers[:i], p.watchers[i+1:]...)
				close(ch)
				return
			}
		}
	}
}

func (p *Packs) setStatus(info PackInfo, state PackState, done, total uint64, app bool, mirror, reason string, retry bool) {
	st := PackStatus{ID: info.ID, Rev: info.Rev, Engine: info.EngineName, State: state, Done: done, Total: total, Mirror: mirror, Reason: reason, WillRetry: retry, ByApp: app}
	p.mu.Lock()
	if state == PackReady {
		delete(p.status, info.Code)
	} else {
		p.status[info.Code] = st
	}
	cb := p.statusCB
	ws := append([]chan PackStatus(nil), p.watchers...)
	for _, ch := range ws {
		select {
		case ch <- st:
		default:
			select {
			case <-ch:
			default:
			}
			select {
			case ch <- st:
			default:
			}
		}
	}
	p.mu.Unlock()
	if cb != nil {
		cb(st)
	}
}

// noteMirror records the URL a pack is being downloaded from (the default loader tells it for each URL it tries).
func (p *Packs) noteMirror(info PackInfo, url string) {
	p.mu.Lock()
	cur, ok := p.status[info.Code]
	p.mu.Unlock()
	if ok && cur.State == PackDownloading {
		p.setStatus(info, PackDownloading, cur.Done, cur.Total, cur.ByApp, url, "", false)
	}
}

func (p *Packs) currentMirror(info PackInfo) string {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.status[info.Code].Mirror
}

// Status is the state of every pack: what is in flight or failed as recorded, else ready (here and verified) or missing.
func (p *Packs) Status() []PackStatus {
	var out []PackStatus
	for c := int32(1); c <= packCount(); c++ {
		out = append(out, p.statusOfCode(c))
	}
	return out
}

// StatusOf is the state of one pack by id; false when it is not a pack of the catalogue.
func (p *Packs) StatusOf(id string) (PackStatus, bool) {
	c, ok := packFind(id)
	if !ok {
		return PackStatus{}, false
	}
	return p.statusOfCode(c), true
}

func (p *Packs) statusOfCode(c int32) PackStatus {
	p.mu.Lock()
	st, ok := p.status[c]
	p.mu.Unlock()
	if ok {
		return st
	}
	info := packInfo(c)
	st = PackStatus{ID: info.ID, Rev: info.Rev, Engine: info.EngineName, State: PackMissing, Total: info.Bytes}
	if p.locate(c) != nil {
		st.State, st.Done = PackReady, info.Bytes
	}
	return st
}

// Summary is the aggregate over the packs in flight.
func (p *Packs) Summary() PackSummary {
	p.mu.Lock()
	defer p.mu.Unlock()
	var s PackSummary
	for _, st := range p.status {
		switch st.State {
		case PackQueued:
			s.Queued++
		case PackDownloading:
			s.ActiveDownloads++
		case PackVerifying:
		default:
			continue
		}
		s.Busy = true
		s.Done += st.Done
		s.Total += st.Total
	}
	return s
}

// EngineReady says whether the engine (kin's name: "tesseract", "ppocr") can read now: registered, and its packs here (its state is `built-in` or `installed`).
func (e *Engines) EngineReady(name string) bool {
	var d struct {
		Engines []struct {
			Name  string `json:"name"`
			State string `json:"state"`
		} `json:"engines"`
	}
	if json.Unmarshal([]byte(e.State()), &d) != nil {
		return false
	}
	for _, en := range d.Engines {
		if en.Name == name {
			return en.State == "built-in" || en.State == "installed"
		}
	}
	return false
}
