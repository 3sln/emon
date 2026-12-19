namespace emon.FinancialMarks;

using System;
using System.Collections.Generic;
using System.Linq;
using emon.Api;

/// <summary>Text to embed and its inclusive cosine cutoff in [-1, 1].</summary>
public sealed record FinancialEmbeddingTerm(string Text, double MinCosine);

/// <summary>Match any include term and no exclude terms.</summary>
public sealed record FinancialEmbeddingRule(IReadOnlyList<FinancialEmbeddingTerm> Include) {
    public FinancialEmbeddingRule(IReadOnlyList<FinancialEmbeddingTerm> include, IReadOnlyList<FinancialEmbeddingTerm> exclude)
        : this(include) => Exclude = exclude;

    public IReadOnlyList<FinancialEmbeddingTerm> Exclude { get; } = Array.Empty<FinancialEmbeddingTerm>();
}

/// <summary>Recognizes printed financial labels using application-owned cosine rules.</summary>
public sealed class FinancialEmbeddingRecognizer {
    public sealed record Match(string Tag, double Confidence, string Term);

    private sealed record EncodedTerm(string Text, int[] Vector, double MinCosine) {
        public double Score(int[] candidate) => LabelScorer.Cosine(candidate, Vector);
    }

    private sealed record EncodedRule(string Tag, EncodedTerm[] Include, EncodedTerm[] Exclude);

    private readonly FinancialEmbedding embedding;
    private readonly EncodedRule[] rules;
    private readonly bool ocrFold;

    private FinancialEmbeddingRecognizer(FinancialEmbedding embedding, List<EncodedRule> rules, bool ocrFold) {
        this.embedding = embedding;
        this.ocrFold = ocrFold;
        this.rules = rules.ToArray();
        OutputTags = Array.AsReadOnly(this.rules.Select(rule => rule.Tag).ToArray());
    }

    /// <summary>Gets the immutable list of configured output tags.</summary>
    public IReadOnlyList<string> OutputTags { get; }

    /// <summary>Validates the configuration and encodes all terms once.</summary>
    public static FinancialEmbeddingRecognizer Create(FinancialEmbedding embedding, IReadOnlyDictionary<string, FinancialEmbeddingRule> mark) {
        return Create(embedding, mark, true);
    }

    public static FinancialEmbeddingRecognizer Create(FinancialEmbedding embedding, IReadOnlyDictionary<string, FinancialEmbeddingRule> mark, bool ocrFold) {
        ArgumentNullException.ThrowIfNull(embedding);
        ArgumentNullException.ThrowIfNull(mark);
        if (mark.Count == 0) throw new ArgumentException("Expected a nonempty mark map.", nameof(mark));
        var rules = new List<EncodedRule>();
        foreach ((string tag, FinancialEmbeddingRule rule) in mark) {
            if (tag == null || !ModelMarks.Identifier.IsMatch(tag) || rule == null) {
                throw new ArgumentException($"Invalid configuration for {tag}.", nameof(mark));
            }
            rules.Add(new EncodedRule(tag, Encode(embedding, rule.Include, $"{tag} include", true),
                Encode(embedding, rule.Exclude, $"{tag} exclude", false)));
        }
        return new FinancialEmbeddingRecognizer(embedding, rules, ocrFold);
    }

    /// <summary>Configures a recognizer with the projection bundled in the add-on.</summary>
    public static FinancialEmbeddingRecognizer CreateDefault(IReadOnlyDictionary<string, FinancialEmbeddingRule> mark) =>
        Create(FinancialEmbedding.LoadDefault(), mark);

    /// <summary>Evaluates the candidate's printed text and returns every qualifying tag.</summary>
    public IReadOnlyList<string> MatchLabels(string? text) {
        return Matches(text).Select(match => match.Tag).ToArray();
    }

    public IReadOnlyList<Match> Matches(string? text) {
        int[] candidate = embedding.Vectors(text, ocrFold);
        if (candidate.Length == 0) return Array.Empty<Match>();
        var matches = new List<Match>();
        foreach (EncodedRule rule in rules) {
            if (Array.Exists(rule.Exclude, term => term.Score(candidate) >= term.MinCosine)) continue;
            EncodedTerm? best = null;
            double confidence = -2;
            foreach (EncodedTerm term in rule.Include) {
                double score = term.Score(candidate);
                if (score >= term.MinCosine && score > confidence) {
                    best = term;
                    confidence = score;
                }
            }
            if (best != null) matches.Add(new Match(rule.Tag, Math.Max(0, confidence), best.Text));
        }
        return matches.AsReadOnly();
    }

    /// <summary>Produces a new live Model with this source's body marks refreshed.</summary>
    public Model Annotate(Model model, string source) {
        ArgumentNullException.ThrowIfNull(model);
        ModelMarks.ValidateSource(source);
        return model.WithMarks(ModelMarks.Build(model.ToJson(new Options.Json()), source, MatchTerms, model.MarkCandidates().ToLookup(span => span.NodeId)));
    }

    /// <summary>Returns replacement overlay records from Model JSON, preserving marks from other sources.</summary>
    public IReadOnlyList<Mark> Marks(string modelJson, string source) {
        ModelMarks.ValidateSource(source);
        return ModelMarks.Build(modelJson, source, MatchTerms);
    }

    private IEnumerable<(string Tag, double? Confidence, string? Term)> MatchTerms(string text) =>
        Matches(text).Select(match => (match.Tag, (double?)match.Confidence, (string?)match.Term));

    private static EncodedTerm[] Encode(FinancialEmbedding embedding, IReadOnlyList<FinancialEmbeddingTerm> terms,
        string name, bool required) {
        if (terms == null || (required && terms.Count == 0)) throw new ArgumentException($"Expected terms for {name}.");
        var encoded = new List<EncodedTerm>();
        foreach (FinancialEmbeddingTerm term in terms) {
            if (term == null || string.IsNullOrWhiteSpace(term.Text)) throw new ArgumentException($"Expected term text for {name}.");
            double cutoff = term.MinCosine;
            if (!double.IsFinite(cutoff) || cutoff < -1 || cutoff > 1) {
                throw new ArgumentException($"Expected a cosine cutoff in [-1, 1] for {name}.");
            }
            int[] vector = embedding.Vectors(term.Text, false);
            if (vector.Length == 0) throw new ArgumentException($"Cannot embed a term for {name}.");
            encoded.Add(new EncodedTerm(term.Text, vector, cutoff));
        }
        return encoded.ToArray();
    }
}
