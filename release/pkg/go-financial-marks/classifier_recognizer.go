package financialmarks

import (
	"errors"
	"fmt"
	"strings"
	"unicode"
	"unicode/utf8"
)

type classifierRecognition struct {
	pack   *Pack
	exact  map[string]string
	byRole map[string]string
}

func (p *Pack) newRecognizer(source string) (*classifierRecognition, error) {
	if p == nil || len(p.heads) == 0 {
		return nil, errors.New("no financial mark pack loaded")
	}
	if !identifier.MatchString(source) {
		return nil, errors.New("invalid financial mark source identifier")
	}
	return &classifierRecognition{pack: p, byRole: make(map[string]string)}, nil
}

// Recognizer prepares tags, aliases, and a provenance source for the pack.
// A spelling or role bound to conflicting tags is left unmarked.
func (p *Pack) Recognizer(source string, tags map[string][]string) (*Recognizer, error) {
	r, err := p.newRecognizer(source)
	if err != nil {
		return nil, err
	}
	r.exact = make(map[string]string)
	for tag, aliases := range tags {
		if !identifier.MatchString(tag) || len(aliases) == 0 {
			return nil, fmt.Errorf("invalid mark definition for %q", tag)
		}
		for _, alias := range aliases {
			label := normalizeLabel(alias)
			if label == "" || !utf8.ValidString(alias) || utf8.RuneCountInString(alias) > labelLimit {
				return nil, fmt.Errorf("invalid mark alias for %q", tag)
			}
			bind(r.exact, label, tag)
			if role := p.acceptedRole(alias); role != "" {
				bind(r.byRole, role, tag)
			}
		}
	}
	return &Recognizer{source: source, matchTags: r.tags}, nil
}

// RecognizerForRoles maps accepted model roles directly to application tags.
// Each configured role must have a loaded head. Unmapped roles and ambiguous
// classifications produce no mark.
func (p *Pack) RecognizerForRoles(source string, roleTags map[string]string) (*Recognizer, error) {
	r, err := p.newRecognizer(source)
	if err != nil {
		return nil, err
	}
	if len(roleTags) == 0 {
		return nil, errors.New("roleTags must map at least one loaded financial role")
	}
	available := make(map[string]bool, len(p.heads))
	for _, head := range p.heads {
		available[head.outputRole()] = true
	}
	for role, tag := range roleTags {
		if !available[role] {
			return nil, fmt.Errorf("financial mark pack has no supported head for %q", role)
		}
		if !identifier.MatchString(tag) {
			return nil, fmt.Errorf("invalid output tag for financial role %q", role)
		}
		r.byRole[role] = tag
	}
	return &Recognizer{source: source, matchTags: r.tags}, nil
}

// Empty is a bound but ambiguous tag and blocks a model fallback.
func bind(index map[string]string, key, tag string) {
	if prior, present := index[key]; present && prior != tag {
		tag = ""
	}
	index[key] = tag
}

func (r *classifierRecognition) identify(text string) string {
	if !strings.ContainsFunc(text, unicode.IsLetter) {
		return ""
	}
	if r.exact != nil {
		if tag, exact := r.exact[normalizeLabel(text)]; exact {
			return tag
		}
	}
	if len(r.byRole) == 0 {
		return ""
	}
	return r.byRole[r.pack.acceptedRole(text)]
}

func (r *classifierRecognition) tags(text string) []string {
	if tag := r.identify(text); tag != "" {
		return []string{tag}
	}
	return nil
}
