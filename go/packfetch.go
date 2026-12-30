package emon

// THE DEFAULT PACK LOADER, Go host (D933; D913 keeps HTTP out of the pack machinery in `packs.go`, which only calls a `PackFetcher`). This is the turnkey layer: `Engines.Defaults`
// installs it unless the app set a fetcher of its own (`Packs().SetFetcher`), and an app can also build one over its own client with `NewHTTPPackFetcher`.
//
// It downloads with the standard library's HTTPS stack (`net/http`, the system trust store), trying the file's URLs in priority order (`Packs.URLs`: the default mirror, the GitHub
// release asset, then the app's mirrors). It reports progress as the bytes arrive and stops when asked. It checks the size and SHA-256 itself and goes on to the next URL when a
// mirror gives other bytes; the registry verifies again, writes the file atomically into the store (`<store>/<id>@<rev>/<file>`) and then deletes the older revisions of the pack.
// Two conversions that need the same pack download it once (the registry serialises fetches and the second finds the pack). Plain `http://` is accepted only for a loopback host
// (a mirror on the development machine); everything else must be `https://`.

import (
	"context"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"time"
)

func httpAllowed(u *url.URL) bool {
	if u.Scheme == "https" {
		return true
	}
	if u.Scheme != "http" {
		return false
	}
	h := u.Hostname()
	if h == "localhost" {
		return true
	}
	ip := net.ParseIP(h)
	return ip != nil && ip.IsLoopback()
}

// NewHTTPPackFetcher is a PackFetcher over `client` (nil: a client with a 20 s dial timeout and no overall timeout) that tries `p.URLs(pack, file)` in order.
func NewHTTPPackFetcher(p *Packs, client *http.Client) PackFetcher {
	if client == nil {
		client = &http.Client{Transport: &http.Transport{Proxy: http.ProxyFromEnvironment, DialContext: (&net.Dialer{Timeout: 20 * time.Second}).DialContext, TLSHandshakeTimeout: 20 * time.Second}}
	}
	return func(pack PackInfo, file PackFile, progress func(done uint64) bool) ([]byte, error) {
		var last error = errors.New("no pack mirrors configured")
		for _, raw := range p.URLs(pack, file) {
			u, err := url.Parse(raw)
			if err != nil || !httpAllowed(u) {
				last = fmt.Errorf("%s: only https URLs are fetched", raw)
				continue
			}
			p.noteMirror(pack, raw)
			b, err := getPackFile(client, raw, file, progress)
			if err == nil {
				return b, nil
			}
			if errors.Is(err, context.Canceled) {
				return nil, err
			}
			last = fmt.Errorf("%s: %w", raw, err)
		}
		return nil, last
	}
}

func getPackFile(client *http.Client, raw string, file PackFile, progress func(done uint64) bool) ([]byte, error) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, raw, nil)
	if err != nil {
		return nil, err
	}
	res, err := client.Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("answered %d", res.StatusCode)
	}
	buf := make([]byte, 0, file.Bytes)
	chunk := make([]byte, 64<<10)
	for {
		n, rerr := res.Body.Read(chunk)
		buf = append(buf, chunk[:n]...)
		if uint64(len(buf)) > file.Bytes {
			return nil, errors.New("gave more bytes than the catalogue's size")
		}
		if n > 0 && progress(uint64(len(buf))) {
			return nil, context.Canceled
		}
		if rerr == io.EOF {
			break
		}
		if rerr != nil {
			return nil, rerr
		}
	}
	if !file.Matches(buf) {
		return nil, errors.New("gave other bytes than the catalogue pins")
	}
	return buf, nil
}
