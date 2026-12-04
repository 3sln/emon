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
    private sealed record EncodedTerm(double[] Vector, double MinCosine) {
        public bool Matches(double[] candidate) {
            double cosine = 0;
            for (int i = 0; i < candidate.Length; i++) cosine += candidate[i] * Vector[i];
            return Math.Clamp(cosine, -1, 1) >= MinCosine;
        }
    }

    private sealed record EncodedRule(string Tag, EncodedTerm[] Include, EncodedTerm[] Exclude);

    private readonly FinancialEmbedding embedding;
    private readonly EncodedRule[] rules;

    private FinancialEmbeddingRecognizer(FinancialEmbedding embedding, List<EncodedRule> rules) {
        this.embedding = embedding;
        this.rules = rules.ToArray();
        OutputTags = Array.AsReadOnly(this.rules.Select(rule => rule.Tag).ToArray());
    }

    /// <summary>Gets the immutable list of configured output tags.</summary>
    public IReadOnlyList<string> OutputTags { get; }

    /// <summary>Validates the configuration and encodes all terms once.</summary>
    public static FinancialEmbeddingRecognizer Create(FinancialEmbedding embedding, IReadOnlyDictionary<string, FinancialEmbeddingRule> mark) {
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
        return new FinancialEmbeddingRecognizer(embedding, rules);
    }

    /// <summary>Configures a recognizer with the projection bundled in the add-on.</summary>
    public static FinancialEmbeddingRecognizer CreateDefault(IReadOnlyDictionary<string, FinancialEmbeddingRule> mark) =>
        Create(FinancialEmbedding.LoadDefault(), mark);

    /// <summary>Evaluates the candidate's printed text and returns every qualifying tag.</summary>
    public IReadOnlyList<string> MatchLabels(string? text) {
        if (embedding.Embed(text) is not double[] candidate) return Array.Empty<string>();
        var matches = new List<string>();
        foreach (EncodedRule rule in rules) {
            if (Array.Exists(rule.Include, term => term.Matches(candidate)) &&
                !Array.Exists(rule.Exclude, term => term.Matches(candidate))) matches.Add(rule.Tag);
        }
        return matches.AsReadOnly();
    }

    /// <summary>Produces a new live Model with this source's body marks refreshed.</summary>
    public Model Annotate(Model model, string source) {
        ArgumentNullException.ThrowIfNull(model);
        return model.WithMarks(Marks(model.ToJson(new Options.Json()), source));
    }

    /// <summary>Returns replacement overlay records from Model JSON, preserving marks from other sources.</summary>
    public IReadOnlyList<Mark> Marks(string modelJson, string source) {
        ModelMarks.ValidateSource(source);
        return ModelMarks.Build(modelJson, source, MatchLabels);
    }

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
            double[] vector = embedding.Embed(term.Text) ?? throw new ArgumentException($"Cannot embed a term for {name}.");
            encoded.Add(new EncodedTerm(vector, cutoff));
        }
        return encoded.ToArray();
    }
}
