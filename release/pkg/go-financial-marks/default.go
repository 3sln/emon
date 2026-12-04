package financialmarks

import (
	"errors"
	"sync"
)

var defaultEmbeddingManifest, defaultEmbeddingWeights []byte

var bundledEmbedding = sync.OnceValues(func() (*Embedding, error) {
	if len(defaultEmbeddingManifest) == 0 || len(defaultEmbeddingWeights) == 0 {
		return nil, errors.New("no bundled financial embedding; use LoadEmbedding with a projection artifact")
	}
	return LoadEmbedding(defaultEmbeddingManifest, defaultEmbeddingWeights)
})

// LoadDefaultEmbedding verifies and returns the projection shipped in the
// optional Go module.
func LoadDefaultEmbedding() (*Embedding, error) {
	return bundledEmbedding()
}

// NewDefaultEmbeddingRecognizer configures the bundled projection with the
// provenance source "financial".
func NewDefaultEmbeddingRecognizer(mark map[string]EmbeddingRule) (*Recognizer, error) {
	embedding, err := LoadDefaultEmbedding()
	if err != nil {
		return nil, err
	}
	return embedding.Recognizer("financial", mark)
}
