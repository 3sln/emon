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
	match     func(string) []EmbeddingMatch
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
	Term       *string  `json:"term,omitempty"`
}

type modelNode struct {
	ID         *int32
	Kind       string
	Text       string
	TextBreaks json.RawMessage
	Lines      json.RawMessage
	At         json.RawMessage
	Marks      []Mark
	Children   []modelNode
}

// Marks returns a replacement mark overlay for an Emon Model 1.x JSON
// document, retaining marks from other sources. The document is not modified.
func (r *Recognizer) Marks(document []byte) ([]Mark, error) {
	return r.marks(document, nil)
}

func (r *Recognizer) marks(document []byte, live map[int32][]labelSpan) ([]Mark, error) {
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
			if node.ID == nil || (node.Kind != "heading" && node.Kind != "paragraph" && node.Kind != "cell" && node.Kind != "term" && node.Kind != "definition") {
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
			if annotate && (r.matchTags != nil || r.match != nil) {
				var breaks []int
				if len(node.TextBreaks) > 0 {
					if err := json.Unmarshal(node.TextBreaks, &breaks); err != nil {
						breaks = nil
					}
				}
				spans := live[*node.ID]
				if live == nil {
					var lines, regions [][]float64
					if json.Unmarshal(node.Lines, &lines) != nil {
						lines = nil
					}
					if json.Unmarshal(node.At, &regions) != nil {
						regions = nil
					}
					spans = savedLabelSpans(node.Text, node.Kind, breaks, lines, regions)
				}
				for _, span := range spans {
					output = append(output, r.recognizeSpan(*node.ID, span)...)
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

func (r *Recognizer) recognizeSpan(id int32, span labelSpan) []Mark {
	var marks []Mark
	if r.match != nil {
		for _, found := range r.match(span.text) {
			confidence, term := found.Confidence, found.Term
			marks = append(marks, Mark{NodeID: id, Tag: found.Tag, Source: r.source, Start: span.start,
				Length: span.length, Confidence: &confidence, Term: &term})
		}
	} else if r.matchTags != nil {
		for _, tag := range r.matchTags(span.text) {
			marks = append(marks, Mark{NodeID: id, Tag: tag, Source: r.source, Start: span.start, Length: span.length})
		}
	}
	return marks
}
