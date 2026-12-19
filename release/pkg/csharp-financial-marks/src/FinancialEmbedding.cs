namespace emon.FinancialMarks;

using System;
using System.IO;
using System.Security.Cryptography;
using System.Linq;
using emon.Api;
using System.Text.Json;
using System.Text.RegularExpressions;

using static emon.FinancialMarks.JsonFields;

/// <summary>A verified signed int8 projection that embeds text as a unit vector.</summary>
public sealed class FinancialEmbedding {
    private const string Format = "emon-label-embedding/1";
    private static readonly Regex ModelIdentifier = new Regex(@"\A[A-Za-z0-9][A-Za-z0-9._:/-]*\z");
    private static readonly Regex Checksum = new Regex(@"\A[0-9a-f]{64}\z");
    private static readonly Lazy<FinancialEmbedding> Default = new(() => Load(ReadResource("manifest.json"), ReadResource("weights.i8")));
    private readonly LabelScorer scorer;

    private FinancialEmbedding(string modelId, LabelScorer scorer) {
        ModelId = modelId;
        this.scorer = scorer;
    }

    /// <summary>The model identifier recorded in the manifest.</summary>
    public string ModelId { get; }

    /// <summary>The length of every returned vector.</summary>
    public int Dimensions => scorer.Dimensions;

    /// <summary>Verifies and returns the projection bundled in the add-on.</summary>
    public static FinancialEmbedding LoadDefault() => Default.Value;

    private static byte[] ReadResource(string name) {
        using Stream resource = typeof(FinancialEmbedding).Assembly.GetManifestResourceStream("Emon.FinancialMarks.Model." + name)
            ?? throw new InvalidOperationException($"This build has no bundled financial projection: {name}.");
        using var bytes = new MemoryStream();
        resource.CopyTo(bytes);
        return bytes.ToArray();
    }

    /// <summary>Verifies the manifest and retains a private copy of the row-major signed weights.</summary>
    public static FinancialEmbedding Load(ReadOnlyMemory<byte> manifest, ReadOnlySpan<byte> input) {
        using JsonDocument document = JsonDocument.Parse(manifest);
        JsonElement root = document.RootElement;
        if (AsString(Field(root, "format")) != Format || AsString(Field(root, "model")) is not string model
            || !ModelIdentifier.IsMatch(model) || AsString(Field(root, "weights_sha256")) is not string checksum
            || !Checksum.IsMatch(checksum)) {
            throw InvalidManifest();
        }
        int buckets = Size(Field(root, "buckets"), 65536);
        int dimensions = Size(Field(root, "dimensions"), 256);
        if ((buckets & (buckets - 1)) != 0) throw InvalidManifest();

        double[] scales;
        JsonElement scalar = Field(root, "weight_scale");
        JsonElement perAxis = Field(root, "weight_scales");
        if (perAxis.ValueKind != JsonValueKind.Undefined) {
            if (scalar.ValueKind != JsonValueKind.Undefined) throw InvalidField("scales");
            scales = Axes(perAxis, dimensions, "scales");
        } else {
            scales = new double[dimensions];
            Array.Fill(scales, Finite(scalar, "scales"));
        }
        JsonElement intercept = Field(root, "bias");
        double[] bias = intercept.ValueKind == JsonValueKind.Undefined
            ? new double[dimensions] : Axes(intercept, dimensions, "bias");
        if (input.Length != buckets * dimensions) throw new FormatException("Invalid financial embedding weight length.");
        byte[] weights = input.ToArray();
        if (!string.Equals(Convert.ToHexString(SHA256.HashData(weights)), checksum, StringComparison.OrdinalIgnoreCase)) {
            throw new FormatException("Financial embedding weight checksum mismatch.");
        }
        return new FinancialEmbedding(model, new LabelScorer(buckets, weights, scales, bias));
    }

    /// <summary>Returns a fresh unit vector or null for text without a nonzero projection.</summary>
    public double[]? Embed(string? text) {
        int[] vector = Vectors(text, false);
        return vector.Length == 0 ? null : vector.Select(q => q / LabelScorer.Q30).ToArray();
    }

    internal int[] Vectors(string? text, bool ocrFold) => scorer.Vectors(text, ocrFold);

    private static int Size(JsonElement value, int max) {
        if (AsNumber(value) is double number && number >= 1 && number <= max && number == (int)number) return (int)number;
        throw InvalidManifest();
    }

    private static double[] Axes(JsonElement value, int dimensions, string field) {
        if (value.ValueKind != JsonValueKind.Array || value.GetArrayLength() != dimensions) throw InvalidField(field);
        var result = new double[dimensions];
        int axis = 0;
        foreach (JsonElement entry in value.EnumerateArray()) result[axis++] = Finite(entry, field);
        return result;
    }

    private static double Finite(JsonElement value, string field) => AsNumber(value) ?? throw InvalidField(field);

    private static FormatException InvalidManifest() => new FormatException("Invalid financial embedding manifest.");

    private static FormatException InvalidField(string field) => new FormatException($"Invalid financial embedding manifest {field}.");
}
