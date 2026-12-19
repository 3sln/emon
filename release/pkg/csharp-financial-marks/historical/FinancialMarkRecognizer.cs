namespace emon.FinancialMarks;

using System;
using System.Collections.Generic;
using emon.Api;

using static emon.FinancialMarks.ModelMarks;

/// <summary>A financial label recognizer with user-specified tag bindings.</summary>
public sealed class FinancialMarkRecognizer {
    private readonly FinancialMarkPack pack;
    private readonly string source;
    private readonly Dictionary<string, string?> exact = new();
    private readonly Dictionary<string, string?> roles = new();

    private FinancialMarkRecognizer(FinancialMarkPack pack, string source) {
        ValidateSource(source);
        this.pack = pack;
        this.source = source;
    }

    internal FinancialMarkRecognizer(FinancialMarkPack pack, string source, IReadOnlyDictionary<string, string[]> aliases)
        : this(pack, source) {
        ArgumentNullException.ThrowIfNull(aliases);
        foreach ((string tag, string[] terms) in aliases) {
            if (tag == null || !Identifier.IsMatch(tag) || terms == null || terms.Length == 0) {
                throw new ArgumentException("Invalid financial mark definition.", nameof(aliases));
            }
            foreach (string term in terms) {
                if (term == null || Labels.ScalarCount(term) > Labels.Limit || Labels.Normalize(term) is not { Length: > 0 } key) {
                    throw new ArgumentException($"Invalid financial mark alias for {tag}.", nameof(aliases));
                }
                Bind(exact, key, tag);
                if (pack.AcceptRole(term) is string role) Bind(roles, role, tag);
            }
        }
    }

    internal FinancialMarkRecognizer(FinancialMarkPack pack, string source, IReadOnlyDictionary<string, string> roleTags)
        : this(pack, source) {
        ArgumentNullException.ThrowIfNull(roleTags);
        if (roleTags.Count == 0) throw new ArgumentException("Map at least one supported financial role to an output tag.", nameof(roleTags));
        foreach ((string role, string tag) in roleTags) {
            if (!pack.SupportsRole(role)) {
                throw new ArgumentException($"Financial recognizer has no supported head for {role}.", nameof(roleTags));
            }
            if (tag == null || !Identifier.IsMatch(tag)) {
                throw new ArgumentException($"Invalid output tag for {role}.", nameof(roleTags));
            }
            roles.Add(role, tag);
        }
    }

    private static void Bind(Dictionary<string, string?> index, string key, string tag) {
        index[key] = index.TryGetValue(key, out string? prior) && prior != tag ? null : tag;
    }

    /// <summary>Recognizes a printed label span and returns its tag, or null for an unrecognized or ambiguous label.</summary>
    public string? MatchLabel(string text) {
        ArgumentNullException.ThrowIfNull(text);
        if (Labels.ScalarCount(text) > Labels.Limit || !Labels.HasLetter(text)) return null;
        if (exact.Count != 0 && exact.TryGetValue(Labels.Normalize(text), out string? exactTag)) return exactTag;
        if (roles.Count == 0 || pack.AcceptRole(text) is not string role) return null;
        return roles.TryGetValue(role, out string? tag) ? tag : null;
    }

    /// <summary>Produces a new live Model that renders its marks in JSON and HTML.</summary>
    public Model Annotate(Model model) {
        ArgumentNullException.ThrowIfNull(model);
        return model.WithMarks(Marks(model.ToJson(new Options.Json())));
    }

    /// <summary>Returns replacement overlay records from Emon Model 1.x JSON, preserving marks from other sources.</summary>
    public IReadOnlyList<Mark> Marks(string modelJson) => Build(modelJson, source,
        text => MatchLabel(text) is string tag ? new[] { (tag, (double?)null, (string?)null) } : Array.Empty<(string, double?, string?)>());
}
