const IDENTIFIER = /^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])/;

function encodeTerms(embed, terms, name, required) {
  if (!Array.isArray(terms) || (required && !terms.length)) {
    throw new TypeError(`Expected terms for ${name}`);
  }
  return Array.from(terms, (term) => {
    const { text, minCosine } = term ?? {};
    if (typeof text !== 'string' || !text.trim()) {
      throw new TypeError(`Expected term text for ${name}`);
    }
    if (!Number.isFinite(minCosine) || minCosine < -1 || minCosine > 1) {
      throw new TypeError(`Expected a cosine cutoff in [-1, 1] for ${name}`);
    }
    const vector = embed(text);
    if (!vector?.length) throw new TypeError(`Cannot embed a term for ${name}`);
    return { text, vector, minCosine };
  });
}

function cosine(candidate, { vector }) {
  let similarity = 0;
  for (let index = 0; index < candidate.length; index++) {
    similarity += candidate[index] * vector[index];
  }
  return Math.min(1, Math.max(-1, similarity));
}

function matches(candidate, term) {
  return cosine(candidate, term) >= term.minCosine;
}

/** Configure a financial mark recognizer backed by a unit-vector embedding model. */
export function createFinancialEmbeddingRecognizer(embedding, { mark } = {}) {
  if (!mark || typeof mark !== 'object' || Array.isArray(mark) || !Object.keys(mark).length) {
    throw new TypeError('Expected a nonempty mark map');
  }
  const embed = embedding.embed.bind(embedding);
  const rules = Object.entries(mark).map(([tag, configured]) => {
    if (!IDENTIFIER.test(tag) || !configured || typeof configured !== 'object') {
      throw new TypeError(`Invalid configuration for ${tag}`);
    }
    const { include, exclude = [] } = configured;
    return {
      tag,
      include: encodeTerms(embed, include, `${tag} include`, true),
      exclude: encodeTerms(embed, exclude, `${tag} exclude`, false),
    };
  });
  return {
    outputTags: Object.freeze(rules.map(({ tag }) => tag)),
    initialize() {
      return ({ text }) => {
        const candidate = embed(text);
        if (!candidate?.length) return [];
        const marks = [];
        for (const { tag, include, exclude } of rules) {
          if (exclude.some(term => matches(candidate, term))) continue;
          // The confidence is the cosine of the nearest matching include term (clamped to [0, 1]); `term` is its text.
          let nearest;
          for (const term of include) {
            const similarity = cosine(candidate, term);
            if (similarity >= term.minCosine && (nearest === undefined || similarity > nearest.similarity)) {
              nearest = { similarity, text: term.text };
            }
          }
          if (nearest) marks.push({ tag, confidence: Math.max(0, nearest.similarity), term: nearest.text });
        }
        return marks;
      };
    },
  };
}
