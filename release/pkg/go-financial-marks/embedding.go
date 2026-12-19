package financialmarks

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"github.com/3sln/emon/go-financial-marks/internal/kin"
	"math"
	"regexp"
	"slices"
)

const embeddingFormat = "emon-label-embedding/1"

var (
	embeddingModelID  = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._:/-]*$`)
	embeddingChecksum = regexp.MustCompile(`^[0-9a-f]{64}$`)
)

// Embedding is a verified label projection. A loaded projection can be shared
// by goroutines.
type Embedding struct {
	model      string
	buckets    int
	dimensions int
	params     []int32
	weights    []byte
}

// LoadEmbedding loads a portable JSON manifest and its row-major signed int8
// weights. It verifies the SHA-256 and retains a private copy of the weights.
func LoadEmbedding(manifest, weights []byte) (*Embedding, error) {
	var fields map[string]json.RawMessage
	var format, model, checksum string
	var buckets, dimensions float64
	if json.Unmarshal(manifest, &fields) != nil ||
		json.Unmarshal(fields["format"], &format) != nil || format != embeddingFormat ||
		json.Unmarshal(fields["model"], &model) != nil || !embeddingModelID.MatchString(model) ||
		json.Unmarshal(fields["buckets"], &buckets) != nil || !embeddingDimension(buckets, 65536) ||
		json.Unmarshal(fields["dimensions"], &dimensions) != nil || !embeddingDimension(dimensions, 256) ||
		json.Unmarshal(fields["weights_sha256"], &checksum) != nil || !embeddingChecksum.MatchString(checksum) {
		return nil, errors.New("invalid financial embedding manifest")
	}
	embedding := &Embedding{model: model, buckets: int(buckets), dimensions: int(dimensions)}
	if embedding.buckets&(embedding.buckets-1) != 0 {
		return nil, errors.New("invalid financial embedding manifest")
	}

	multipliers := make([]float64, embedding.dimensions)
	if raw, perAxis := fields["weight_scales"]; perAxis {
		var scales []*float64
		if _, hasScalar := fields["weight_scale"]; hasScalar ||
			json.Unmarshal(raw, &scales) != nil || len(scales) != embedding.dimensions {
			return nil, errors.New("invalid financial embedding manifest scales")
		}
		for i, scale := range scales {
			if scale == nil || *scale <= 0 {
				return nil, errors.New("invalid financial embedding manifest scales")
			}
			multipliers[i] = *scale
		}
	} else {
		var scale float64
		if json.Unmarshal(fields["weight_scale"], &scale) != nil || scale <= 0 {
			return nil, errors.New("invalid financial embedding manifest scales")
		}
		for i := range multipliers {
			multipliers[i] = scale
		}
	}

	offsets := make([]float64, embedding.dimensions)
	if raw, hasBias := fields["bias"]; hasBias {
		var bias []*float64
		if json.Unmarshal(raw, &bias) != nil || len(bias) != embedding.dimensions {
			return nil, errors.New("invalid financial embedding manifest bias")
		}
		for i, offset := range bias {
			if offset == nil {
				return nil, errors.New("invalid financial embedding manifest bias")
			}
			offsets[i] = *offset
		}
	}

	if len(weights) != embedding.buckets*embedding.dimensions {
		return nil, errors.New("invalid financial embedding weight length")
	}
	embedding.weights = slices.Clone(weights)
	digest := sha256.Sum256(embedding.weights)
	if hex.EncodeToString(digest[:]) != checksum {
		return nil, errors.New("financial embedding weight checksum mismatch")
	}

	params, err := kin.LabelParameters(multipliers, offsets)
	if err != nil {
		return nil, err
	}
	embedding.params = params
	return embedding, nil
}

func embeddingDimension(value, limit float64) bool {
	return value >= 1 && value <= limit && value == math.Trunc(value)
}

// Model returns the identifier of the projection model.
func (e *Embedding) Model() string { return e.model }

// Dimensions returns the number of coordinates in each vector.
func (e *Embedding) Dimensions() int { return e.dimensions }

// Embed returns a fresh unit vector or nil when the input has no nonzero
// projection. The returned slice belongs to the caller.
func (e *Embedding) Embed(text string) []float64 {
	vector := e.vectors(text, false)
	if len(vector) == 0 {
		return nil
	}
	result := make([]float64, len(vector))
	for i, value := range vector {
		result[i] = float64(value) / kin.LabelQ30
	}
	return result
}

func (e *Embedding) vectors(text string, ocrFold bool) []int32 {
	return kin.LabelVectors(text, e.buckets, e.weights, e.params, ocrFold)
}
