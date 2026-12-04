package financialmarks

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"slices"
)

const (
	packFormat  = "emon-financial-label-pack/1"
	rolesHead   = "financial_roles"
	payableRole = "payable_total"
	dateRole    = "transaction_date"
	timeRole    = "transaction_time"
)

type modelSpec struct {
	Roles              []string   `json:"roles"`
	Buckets            int        `json:"buckets"`
	Bias               []*float64 `json:"bias"`
	WeightScale        float64    `json:"weight_scale"`
	SHA256             string     `json:"sha256"`
	PayableProbability *float64   `json:"payable_min_probability"`
	PayableMargin      *float64   `json:"payable_min_margin"`
	MinProbability     *float64   `json:"min_probability"`
}

type headSpec struct {
	Offset *int      `json:"offset"`
	Length int       `json:"length"`
	Model  modelSpec `json:"model"`
}

type labelModel struct {
	roles   []string
	buckets int
	bias    []float64
	scale   float64
	weights []byte
}

type modelHead struct {
	name         string
	model        *labelModel
	payableIndex int
	probability  float64
	margin       float64
}

func (h modelHead) outputRole() string {
	if h.name == rolesHead {
		return payableRole
	}
	return h.name
}

// Pack is a verified model pack. A loaded pack can be shared by goroutines.
type Pack struct {
	heads []modelHead
}

// LoadPack verifies every declared head against its manifest and copies its
// weight bytes. Financial roles are required; the date and time heads are optional.
func LoadPack(manifest, weights []byte) (*Pack, error) {
	var spec struct {
		Format string
		Model  string
		Heads  map[string]headSpec
	}
	if err := json.Unmarshal(manifest, &spec); err != nil {
		return nil, fmt.Errorf("invalid financial mark pack manifest: %w", err)
	}
	if _, ok := spec.Heads[rolesHead]; spec.Format != packFormat || spec.Model == "" || !ok {
		return nil, errors.New("invalid financial mark pack manifest")
	}
	for name := range spec.Heads {
		if name != rolesHead && name != dateRole && name != timeRole {
			return nil, fmt.Errorf("unknown financial mark head %q", name)
		}
	}
	pack := &Pack{}
	end := 0
	for _, name := range []string{rolesHead, dateRole, timeRole} {
		entry, ok := spec.Heads[name]
		if !ok {
			continue
		}
		if entry.Offset == nil || *entry.Offset != end || entry.Length < 1 || entry.Length > len(weights)-end {
			return nil, fmt.Errorf("invalid financial mark pack head range: %s", name)
		}
		m, err := loadModel(entry.Model, weights[end:end+entry.Length])
		if err != nil {
			return nil, fmt.Errorf("financial mark head %s: %w", name, err)
		}
		h := modelHead{name: name, model: m}
		if name == rolesHead {
			h.payableIndex = slices.Index(m.roles, payableRole)
			if h.payableIndex < 0 || len(m.roles) < 2 {
				return nil, errors.New("financial mark model needs a payable role and a competing role")
			}
			if !validProbability(entry.Model.PayableProbability) || !validProbability(entry.Model.PayableMargin) {
				return nil, errors.New("invalid payable acceptance thresholds")
			}
			h.probability, h.margin = *entry.Model.PayableProbability, *entry.Model.PayableMargin
		} else {
			if len(m.roles) != 1 || m.roles[0] != name || !validProbability(entry.Model.MinProbability) {
				return nil, fmt.Errorf("invalid %s head role or acceptance threshold", name)
			}
			h.probability = *entry.Model.MinProbability
		}
		pack.heads = append(pack.heads, h)
		end += entry.Length
	}
	if end != len(weights) {
		return nil, errors.New("unexpected trailing bytes in financial mark pack")
	}
	return pack, nil
}

func validProbability(v *float64) bool {
	return v != nil && *v >= 0 && *v <= 1
}

func loadModel(spec modelSpec, weights []byte) (*labelModel, error) {
	roleCount, buckets := len(spec.Roles), spec.Buckets
	if roleCount < 1 || roleCount > 64 || len(spec.Bias) != roleCount ||
		buckets < 1 || buckets > 65536 || buckets&(buckets-1) != 0 ||
		!(spec.WeightScale > 0) || math.IsInf(spec.WeightScale, 0) {
		return nil, errors.New("invalid financial mark model manifest")
	}
	seen := make(map[string]bool, roleCount)
	bias := make([]float64, roleCount)
	for i, role := range spec.Roles {
		if role == "" || seen[role] || spec.Bias[i] == nil || math.IsNaN(*spec.Bias[i]) || math.IsInf(*spec.Bias[i], 0) {
			return nil, errors.New("invalid financial mark role or bias")
		}
		seen[role] = true
		bias[i] = *spec.Bias[i]
	}
	if len(weights) != buckets*roleCount {
		return nil, errors.New("invalid financial mark model weight length")
	}
	owned := slices.Clone(weights)
	digest := sha256.Sum256(owned)
	if hex.EncodeToString(digest[:]) != spec.SHA256 {
		return nil, errors.New("financial mark model checksum mismatch")
	}
	return &labelModel{
		roles: slices.Clone(spec.Roles), buckets: buckets, bias: bias,
		scale: spec.WeightScale, weights: owned,
	}, nil
}

func (m *labelModel) score(text string) []float64 {
	counts := features(text, m.buckets)
	sums := make([]int, len(m.roles))
	var sumSquares int
	for bucket, count := range counts {
		sumSquares += count * count
		for role := range sums {
			sums[role] += count * int(int8(m.weights[bucket*len(sums)+role]))
		}
	}
	if sumSquares == 0 {
		return nil
	}
	factor := m.scale / math.Sqrt(float64(sumSquares))
	logits := make([]float64, len(sums))
	for i, sum := range sums {
		logits[i] = float64(sum)*factor + m.bias[i]
	}
	if len(logits) == 1 {
		logits[0] = 1 / (1 + math.Exp(-logits[0]))
		return logits
	}
	largest := slices.Max(logits)
	total := 0.0
	for i, logit := range logits {
		logits[i] = math.Exp(logit - largest)
		total += logits[i]
	}
	for i := range logits {
		logits[i] /= total
	}
	return logits
}

func (h modelHead) accepts(text string) bool {
	score := h.model.score(text)
	if len(score) == 0 {
		return false
	}
	if h.name != rolesHead {
		return score[0] >= h.probability
	}
	probability, rival := score[h.payableIndex], -1.0
	for i, other := range score {
		if i != h.payableIndex && other > rival {
			rival = other
		}
	}
	return probability > rival && probability >= h.probability && probability-rival >= h.margin
}

func (p *Pack) acceptedRole(text string) string {
	role := ""
	for _, head := range p.heads {
		if !head.accepts(text) {
			continue
		}
		if role != "" {
			return ""
		}
		role = head.outputRole()
	}
	return role
}
