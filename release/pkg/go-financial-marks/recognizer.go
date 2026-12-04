// Package financialmarks recognizes Emon label spans with financial embeddings.
package financialmarks

import (
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"sort"
)

var identifier = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._:/-]*$`)
var modelVersion = regexp.MustCompile(`^1\.(0|[1-9][0-9]*)$`)

// Recognizer binds application tags to financial label matches.
// The recognizer can be reused across documents and goroutines.
type Recognizer struct {
	source    string
	matchTags func(string) []string
}

// Mark identifies a printed span of an Emon block in Unicode scalar offsets.
// Existing marks from other sources can carry confidence. The financial
// recognizer does not attach confidence to its marks.
type Mark struct {
	NodeID     int32    `json:"nodeId"`
	Tag        string   `json:"tag"`
	Source     string   `json:"source"`
	Start      int32    `json:"start"`
	Length     int32    `json:"length"`
	Confidence *float64 `json:"confidence,omitempty"`
}

type modelNode struct {
	ID         *int32
	Kind       string
	Text       string
	TextBreaks json.RawMessage
	Marks      []Mark
	Children   []modelNode
}

// Marks returns a replacement mark overlay for an Emon Model 1.x JSON
// document, retaining marks from other sources. The document is not modified.
func (r *Recognizer) Marks(document []byte) ([]Mark, error) {
	var model struct {
		Emon      string
		Body      modelNode
		Furniture []modelNode
	}
	if err := json.Unmarshal(document, &model); err != nil {
		return nil, fmt.Errorf("invalid Emon Model JSON: %w", err)
	}
	if !modelVersion.MatchString(model.Emon) || model.Body.Kind != "document" {
		return nil, errors.New("annotation requires a Model 1.x JSON document")
	}
	var output []Mark
	walk := func(root *modelNode, annotate bool) {
		pending := []*modelNode{root}
		for len(pending) > 0 {
			node := pending[len(pending)-1]
			pending = pending[:len(pending)-1]
			for i := len(node.Children) - 1; i >= 0; i-- {
				pending = append(pending, &node.Children[i])
			}
			if node.ID == nil || (node.Kind != "heading" && node.Kind != "paragraph" && node.Kind != "cell") {
				continue
			}
			nodeStart := len(output)
			for _, mark := range node.Marks {
				if annotate && mark.Source == r.source {
					continue
				}
				mark.NodeID = *node.ID
				output = append(output, mark)
			}
			if annotate && r.matchTags != nil {
				var breaks []int
				if len(node.TextBreaks) > 0 {
					if err := json.Unmarshal(node.TextBreaks, &breaks); err != nil {
						breaks = nil
					}
				}
				for _, span := range labelSpansForBlock(node.Text, node.Kind, breaks) {
					for _, tag := range r.matchTags(span.text) {
						output = append(output, Mark{NodeID: *node.ID, Tag: tag, Source: r.source, Start: span.start, Length: span.length})
					}
				}
			}
			nodeMarks := output[nodeStart:]
			sort.SliceStable(nodeMarks, func(i, j int) bool {
				return nodeMarks[i].Start < nodeMarks[j].Start
			})
		}
	}
	walk(&model.Body, true)
	for i := range model.Furniture {
		walk(&model.Furniture[i], false)
	}
	return output, nil
}
