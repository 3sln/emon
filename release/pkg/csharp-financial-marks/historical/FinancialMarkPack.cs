namespace emon.FinancialMarks;

using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

using static emon.FinancialMarks.JsonFields;

/// <summary>A verified financial label model pack. Loaded packs can be shared between threads.</summary>
public sealed class FinancialMarkPack {
    private const string Format = "emon-financial-label-pack/1";
    private const string RolesHead = "financial_roles";
    private const string ResourcePrefix = "Emon.FinancialMarks.Model.";
    internal const string PayableRole = "payable_total";
    private static readonly string[] HeadNames = { RolesHead, "transaction_date", "transaction_time" };
    private static readonly Lazy<FinancialMarkPack> Default = new(() => Load(ReadResource("manifest.json"), ReadResource("weights.i8")));
    private readonly ModelHead[] heads;

    private FinancialMarkPack(ModelHead[] heads) {
        this.heads = heads;
    }

    /// <summary>Verifies and returns the model supplied with the optional financial marks package.</summary>
    public static FinancialMarkPack LoadDefault() => Default.Value;

    /// <summary>Binds aliases to the bundled model using the source name <c>financial</c>.</summary>
    public static FinancialMarkRecognizer CreateDefaultRecognizer(IReadOnlyDictionary<string, string[]> aliases) =>
        LoadDefault().CreateRecognizer("financial", aliases);

    /// <summary>Maps bundled model roles to output tags using the source name <c>financial</c>.</summary>
    public static FinancialMarkRecognizer CreateDefaultRecognizerForRoles(IReadOnlyDictionary<string, string> roleTags) =>
        LoadDefault().CreateRecognizerForRoles("financial", roleTags);

    private static byte[] ReadResource(string name) {
        using Stream resource = typeof(FinancialMarkPack).Assembly.GetManifestResourceStream(ResourcePrefix + name)
            ?? throw new InvalidOperationException("This build has no bundled financial mark pack. Use Load with a shared artifact.");
        using var bytes = new MemoryStream();
        resource.CopyTo(bytes);
        return bytes.ToArray();
    }

    /// <summary>Verifies the head ranges and each SHA-256, and takes a private copy of the weights.</summary>
    public static FinancialMarkPack Load(ReadOnlyMemory<byte> manifest, ReadOnlySpan<byte> weights) {
        if ("\uFF21".Normalize(NormalizationForm.FormKC) != "A") {
            throw new PlatformNotSupportedException("Financial marks require .NET Unicode normalization. Enable globalization in the host application.");
        }
        using JsonDocument document = JsonDocument.Parse(manifest);
        JsonElement root = document.RootElement;
        JsonElement table = Field(root, "heads");
        if (AsString(Field(root, "format")) != Format || string.IsNullOrEmpty(AsString(Field(root, "model")))
            || table.ValueKind != JsonValueKind.Object || !table.TryGetProperty(RolesHead, out _)) {
            throw new FormatException("Invalid financial mark pack manifest.");
        }
        foreach (JsonProperty entry in table.EnumerateObject()) {
            if (Array.IndexOf(HeadNames, entry.Name) < 0) throw new FormatException($"Unknown financial mark head {entry.Name}.");
        }

        var loaded = new List<ModelHead>(HeadNames.Length);
        int end = 0;
        foreach (string name in HeadNames) {
            if (!table.TryGetProperty(name, out JsonElement entry)) continue;
            if (AsInt(Field(entry, "offset")) != end || AsInt(Field(entry, "length")) is not int length
                || length < 1 || length > weights.Length - end) {
                throw new FormatException($"Invalid financial mark pack head range for {name}.");
            }
            JsonElement specification = Field(entry, "model");
            LabelModel model = LabelModel.Load(specification, weights.Slice(end, length));
            if (name == RolesHead) {
                int payable = Array.IndexOf(model.Roles, PayableRole);
                if (payable < 0 || model.Roles.Length < 2) {
                    throw new FormatException("Financial mark model needs a payable role and a competing role.");
                }
                loaded.Add(new ModelHead(PayableRole, model, Probability(specification, "payable_min_probability"),
                    payable, Probability(specification, "payable_min_margin")));
            } else {
                if (model.Roles.Length != 1 || model.Roles[0] != name) {
                    throw new FormatException($"Financial mark model is missing the {name} head.");
                }
                loaded.Add(new ModelHead(name, model, Probability(specification, "min_probability")));
            }
            end += length;
        }
        if (end != weights.Length) throw new FormatException("Unexpected trailing bytes in financial mark pack.");
        return new FinancialMarkPack(loaded.ToArray());
    }

    /// <summary>Bind user-specified mark tags and aliases to this pack.</summary>
    public FinancialMarkRecognizer CreateRecognizer(string source, IReadOnlyDictionary<string, string[]> aliases) {
        return new FinancialMarkRecognizer(this, source, aliases);
    }

    /// <summary>Maps supported model roles directly to application tags without aliases.</summary>
    public FinancialMarkRecognizer CreateRecognizerForRoles(string source, IReadOnlyDictionary<string, string> roleTags) =>
        new FinancialMarkRecognizer(this, source, roleTags);

    internal bool SupportsRole(string role) => Array.Exists(heads, head => head.Role == role);

    internal string? AcceptRole(string text) {
        string? selected = null;
        foreach (ModelHead head in heads) {
            if (!head.Accepts(text)) continue;
            if (selected != null) return null;
            selected = head.Role;
        }
        return selected;
    }

    private static double Probability(JsonElement element, string property) {
        if (AsNumber(Field(element, property)) is double value && value >= 0 && value <= 1) return value;
        throw new FormatException($"Invalid acceptance threshold {property}.");
    }

    private sealed record ModelHead(string Role, LabelModel Model, double Probability, int Payable = -1, double Margin = 0.0) {
        internal bool Accepts(string text) {
            double[]? probabilities = Model.Score(text);
            if (probabilities == null) return false;
            if (Payable < 0) return probabilities[0] >= Probability;
            double rival = -1;
            for (int i = 0; i < probabilities.Length; i++) {
                if (i != Payable) rival = Math.Max(rival, probabilities[i]);
            }
            double value = probabilities[Payable];
            return value > rival && value >= Probability && value - rival >= Margin;
        }
    }
}

internal sealed class LabelModel {
    internal readonly string[] Roles;
    private readonly int buckets;
    private readonly double[] bias;
    private readonly double scale;
    private readonly byte[] weights;

    private LabelModel(string[] roles, int buckets, double[] bias, double scale, byte[] weights) {
        Roles = roles;
        this.buckets = buckets;
        this.bias = bias;
        this.scale = scale;
        this.weights = weights;
    }

    internal static LabelModel Load(JsonElement specification, ReadOnlySpan<byte> weights) {
        JsonElement rolesInfo = Field(specification, "roles");
        JsonElement biasInfo = Field(specification, "bias");
        string? checksum = AsString(Field(specification, "sha256"));
        if (rolesInfo.ValueKind != JsonValueKind.Array || rolesInfo.GetArrayLength() is < 1 or > 64
            || biasInfo.ValueKind != JsonValueKind.Array || biasInfo.GetArrayLength() != rolesInfo.GetArrayLength()
            || AsInt(Field(specification, "buckets")) is not int buckets
            || buckets < 1 || buckets > 65536 || (buckets & (buckets - 1)) != 0
            || AsNumber(Field(specification, "weight_scale")) is not double scale
            || scale <= 0 || checksum is null || checksum.Length != 64) {
            throw new FormatException("Invalid financial mark model manifest.");
        }
        var roles = new string[rolesInfo.GetArrayLength()];
        var bias = new double[roles.Length];
        var names = new HashSet<string>();
        for (int i = 0; i < roles.Length; i++) {
            string? role = AsString(rolesInfo[i]);
            if (string.IsNullOrEmpty(role) || !names.Add(role)
                || AsNumber(biasInfo[i]) is not double intercept) {
                throw new FormatException("Invalid financial mark model role or bias.");
            }
            roles[i] = role;
            bias[i] = intercept;
        }
        if (weights.Length != buckets * roles.Length) throw new FormatException("Invalid financial mark model weight length.");
        byte[] copy = weights.ToArray();
        string digest = Convert.ToHexString(SHA256.HashData(copy)).ToLowerInvariant();
        if (digest != checksum) throw new FormatException("Financial mark model checksum mismatch.");
        return new LabelModel(roles, buckets, bias, scale, copy);
    }

    internal double[]? Score(string text) {
        var sums = new int[Roles.Length];
        int squares = 0;
        foreach ((int bucket, int count) in Labels.Features(text, buckets)) {
            squares += count * count;
            int start = bucket * sums.Length;
            for (int i = 0; i < sums.Length; i++) sums[i] += count * unchecked((sbyte)weights[start + i]);
        }
        if (squares == 0) return null;
        double normalization = scale / Math.Sqrt(squares);
        var logits = new double[sums.Length];
        double max = double.NegativeInfinity;
        for (int i = 0; i < sums.Length; i++) {
            logits[i] = sums[i] * normalization + bias[i];
            max = Math.Max(max, logits[i]);
        }
        if (logits.Length == 1) {
            logits[0] = 1 / (1 + Math.Exp(-logits[0]));
            return logits;
        }
        double total = 0;
        for (int i = 0; i < logits.Length; i++) {
            logits[i] = Math.Exp(logits[i] - max);
            total += logits[i];
        }
        for (int i = 0; i < logits.Length; i++) logits[i] /= total;
        return logits;
    }
}
