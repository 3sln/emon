package financialmarks

import (
	"errors"
	"fmt"
	"github.com/3sln/emon/go-financial-marks/internal/kin"
	"math"
	"slices"
	"strings"
)

// EmbeddingTerm supplies wording and an inclusive cosine cutoff in [-1, 1].
type EmbeddingTerm struct {
	Text      string
	MinCosine float64
}

// EmbeddingRule emits its tag when any include term matches and no exclude
// term matches. At least one include term is required.
type EmbeddingRule struct {
	Include []EmbeddingTerm
	Exclude []EmbeddingTerm
}

type encodedEmbeddingTerm struct {
	text      string
	vector    []int32
	minCosine float64
}

type encodedEmbeddingRule struct {
	tag              string
	include, exclude []encodedEmbeddingTerm
}

type embeddingRecognition struct {
	embedding *Embedding
	rules     []encodedEmbeddingRule
	ocrFold   bool
}

// Recognizer uses the projection to recognize application tags on label text.
// It encodes terms at construction and evaluates tags independently. Tags from
// the same candidate are emitted in lexical order.
func (e *Embedding) Recognizer(source string, mark map[string]EmbeddingRule) (*Recognizer, error) {
	return e.RecognizerWithOCRFold(source, mark, true)
}

func (e *Embedding) RecognizerWithOCRFold(source string, mark map[string]EmbeddingRule, ocrFold bool) (*Recognizer, error) {
	if e == nil || e.dimensions == 0 {
		return nil, errors.New("no financial embedding loaded")
	}
	if !identifier.MatchString(source) {
		return nil, errors.New("invalid financial mark source identifier")
	}
	if len(mark) == 0 {
		return nil, errors.New("embedding recognizer requires at least one output tag")
	}
	tags := make([]string, 0, len(mark))
	for tag := range mark {
		tags = append(tags, tag)
	}
	slices.Sort(tags)
	rules := make([]encodedEmbeddingRule, 0, len(tags))
	for _, tag := range tags {
		rule := mark[tag]
		if !identifier.MatchString(tag) {
			return nil, fmt.Errorf("invalid financial embedding output tag %q", tag)
		}
		if len(rule.Include) == 0 {
			return nil, fmt.Errorf("expected include terms for %q", tag)
		}
		include, err := e.encodeTerms(rule.Include)
		if err != nil {
			return nil, fmt.Errorf("tag %q include: %w", tag, err)
		}
		exclude, err := e.encodeTerms(rule.Exclude)
		if err != nil {
			return nil, fmt.Errorf("tag %q exclude: %w", tag, err)
		}
		rules = append(rules, encodedEmbeddingRule{tag: tag, include: include, exclude: exclude})
	}
	recognition := &embeddingRecognition{embedding: e, rules: rules, ocrFold: ocrFold}
	return &Recognizer{source: source, match: recognition.matches}, nil
}

func (e *Embedding) encodeTerms(terms []EmbeddingTerm) ([]encodedEmbeddingTerm, error) {
	encoded := make([]encodedEmbeddingTerm, 0, len(terms))
	for _, term := range terms {
		if strings.TrimSpace(term.Text) == "" {
			return nil, errors.New("expected term text")
		}
		if !(term.MinCosine >= -1 && term.MinCosine <= 1) {
			return nil, errors.New("expected a cosine cutoff in [-1, 1]")
		}
		vector := e.vectors(term.Text, false)
		if len(vector) == 0 {
			return nil, fmt.Errorf("cannot embed term %q", term.Text)
		}
		encoded = append(encoded, encodedEmbeddingTerm{text: term.Text, vector: vector, minCosine: term.MinCosine})
	}
	return encoded, nil
}

// EmbeddingMatch records the nearest configured include term.
type EmbeddingMatch struct {
	Tag        string
	Confidence float64
	Term       string
}

func (r *embeddingRecognition) matches(text string) []EmbeddingMatch {
	vectors := r.embedding.vectors(text, r.ocrFold)
	if len(vectors) == 0 {
		return nil
	}
	var matches []EmbeddingMatch
	for _, rule := range r.rules {
		veto := slices.ContainsFunc(rule.exclude, func(term encodedEmbeddingTerm) bool {
			return kin.LabelCosine(vectors, term.vector) >= term.minCosine
		})
		if veto {
			continue
		}
		best := -2.0
		matched := ""
		for _, term := range rule.include {
			score := kin.LabelCosine(vectors, term.vector)
			if score >= term.minCosine && score > best {
				best, matched = score, term.text
			}
		}
		if best >= -1 {
			matches = append(matches, EmbeddingMatch{rule.tag, math.Max(0, best), matched})
		}
	}
	return matches
}
