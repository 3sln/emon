//go:build emon_go_sdk

package financialmarks

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	emon "github.com/3sln/emon/go"
)

func TestLiveGoModelAnnotation(t *testing.T) {
	dir := os.Getenv("EMON_ROOT")
	if dir == "" {
		dir = "../../.."
	}
	input, err := os.ReadFile(filepath.Join(dir, "test/corpus/synth/pdf/receipt-europe.pdf"))
	if err != nil {
		t.Fatal(err)
	}
	options := emon.DefaultOptions()
	original, err := emon.NewEngine(emon.DefaultConfig()).Convert([]emon.Input{emon.BytesInput(input)}, options)
	if err != nil {
		t.Fatal(err)
	}
	manifest, weights := packFixture(t, false)
	pack, err := LoadPack(manifest, weights)
	if err != nil {
		t.Fatal(err)
	}
	r, err := pack.Recognizer("financial", map[string][]string{"tax": {"Tax"}})
	if err != nil {
		t.Fatal(err)
	}
	beforeJSON, beforeHTML := original.ToJSON(emon.JSONOptions{}), original.ToHTML(emon.DefaultHTMLOptions())
	annotated, err := r.Annotate(original)
	if err != nil {
		t.Fatal(err)
	}
	if annotated == original ||
		!strings.Contains(annotated.ToJSON(emon.JSONOptions{}), `"marks":[{"tag":"tax","source":"financial","start":0,"length":3}]`) ||
		!strings.Contains(annotated.ToHTML(emon.DefaultHTMLOptions()), `data-emon-marks="[{&quot;tag&quot;:&quot;tax&quot;`) {
		t.Fatal("live Model did not render the financial annotation")
	}
	if original.ToJSON(emon.JSONOptions{}) != beforeJSON || original.ToHTML(emon.DefaultHTMLOptions()) != beforeHTML {
		t.Fatal("annotation mutated the original Model")
	}
}
