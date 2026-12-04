//go:build emon_go_sdk

package financialmarks

import (
	"errors"

	emon "github.com/3sln/emon/go"
)

// Annotate returns a marked copy of a live Emon Model using the existing Go SDK
// overlay. This bridge requires a Go SDK version that exposes Model.WithMarks.
func (r *Recognizer) Annotate(model *emon.Model) (*emon.Model, error) {
	if model == nil {
		return nil, errors.New("annotation requires a live Emon Model")
	}
	marks, err := r.Marks([]byte(model.ToJSON(emon.JSONOptions{})))
	if err != nil {
		return nil, err
	}
	overlay := make([]emon.Mark, len(marks))
	for i, mark := range marks {
		overlay[i] = emon.Mark{
			NodeID: mark.NodeID, Tag: mark.Tag, Source: mark.Source,
			Start: mark.Start, Length: mark.Length, Confidence: mark.Confidence,
		}
	}
	return model.WithMarks(overlay)
}
