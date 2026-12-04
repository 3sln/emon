package financialmarks

import (
	"errors"
	"sync"
)

var defaultManifest, defaultWeights []byte

var bundledPack = sync.OnceValues(func() (*Pack, error) {
	if len(defaultManifest) == 0 || len(defaultWeights) == 0 {
		return nil, errors.New("no bundled financial mark pack; use LoadPack with a shared artifact")
	}
	return LoadPack(defaultManifest, defaultWeights)
})

// LoadDefaultPack verifies and returns the model supplied with the optional Go module.
func LoadDefaultPack() (*Pack, error) {
	return bundledPack()
}

// NewDefaultRecognizer binds aliases to the bundled pack using the source "financial".
func NewDefaultRecognizer(aliases map[string][]string) (*Recognizer, error) {
	pack, err := LoadDefaultPack()
	if err != nil {
		return nil, err
	}
	return pack.Recognizer("financial", aliases)
}

// NewDefaultRoleRecognizer maps loaded roles from the bundled pack to application
// tags using the source "financial".
func NewDefaultRoleRecognizer(roleTags map[string]string) (*Recognizer, error) {
	pack, err := LoadDefaultPack()
	if err != nil {
		return nil, err
	}
	return pack.RecognizerForRoles("financial", roleTags)
}
