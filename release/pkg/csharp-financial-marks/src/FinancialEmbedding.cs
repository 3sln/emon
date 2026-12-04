namespace emon.FinancialMarks;

using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

using static emon.FinancialMarks.JsonFields;

/// <summary>A verified signed int8 projection that embeds text as a unit vector.</summary>
public sealed class FinancialEmbedding {
    private const string Format = "emon-label-embedding/1";
    private static readonly Regex ModelIdentifier = new Regex(@"\A[A-Za-z0-9][A-Za-z0-9._:/-]*\z");
    private static readonly Regex Checksum = new Regex(@"\A[0-9a-f]{64}\z");
    private static readonly Lazy<FinancialEmbedding> Default = new(() => Load(ReadResource("manifest.json"), ReadResource("weights.i8")));
    private readonly int buckets;
    private readonly double[] multipliers;
    private readonly double[] offsets;
    private readonly byte[] weights;

    private FinancialEmbedding(string modelId, int buckets, double[] multipliers, double[] offsets, byte[] weights) {
        ModelId = modelId;
        this.buckets = buckets;
        this.multipliers = multipliers;
        this.offsets = offsets;
        this.weights = weights;
    }

    /// <summary>The model identifier recorded in the manifest.</summary>
    public string ModelId { get; }

    /// <summary>The length of every returned vector.</summary>
    public int Dimensions => multipliers.Length;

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
        if ("\uFF21".Normalize(NormalizationForm.FormKC) != "A") {
            throw new PlatformNotSupportedException("Financial embeddings require .NET Unicode normalization. Enable globalization in the host application.");
        }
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
        double magnitude = 0;
        for (int axis = 0; axis < dimensions; axis++) {
            if (scales[axis] <= 0) throw InvalidField("scales");
            magnitude = Math.Max(magnitude, Math.Max(scales[axis], Math.Abs(bias[axis])));
        }
        if (input.Length != buckets * dimensions) throw new FormatException("Invalid financial embedding weight length.");
        byte[] weights = input.ToArray();
        if (!string.Equals(Convert.ToHexString(SHA256.HashData(weights)), checksum, StringComparison.OrdinalIgnoreCase)) {
            throw new FormatException("Financial embedding weight checksum mismatch.");
        }
        // A common divisor stabilizes projection with large scales and offsets without changing its direction.
        for (int axis = 0; axis < dimensions; axis++) {
            scales[axis] /= magnitude;
            bias[axis] /= magnitude;
        }
        return new FinancialEmbedding(model, buckets, scales, bias, weights);
    }

    /// <summary>Returns a fresh unit vector or null for text without a nonzero projection.</summary>
    public double[]? Embed(string? text) {
        if (text == null || Labels.ScalarCount(text) > Labels.Limit) return null;
        int dimensions = Dimensions;
        var sums = new long[dimensions];
        long inputSquared = 0;
        foreach ((int bucket, int count) in Labels.Features(text, buckets)) {
            inputSquared += (long)count * count;
            int row = bucket * dimensions;
            for (int axis = 0; axis < dimensions; axis++) {
                sums[axis] += (long)count * unchecked((sbyte)weights[row + axis]);
            }
        }
        if (inputSquared == 0) return null;
        double inputNorm = Math.Sqrt(inputSquared);
        var result = new double[dimensions];
        double outputNorm = 0;
        for (int axis = 0; axis < dimensions; axis++) {
            result[axis] = (sums[axis] / inputNorm) * multipliers[axis] + offsets[axis];
            outputNorm = double.Hypot(outputNorm, result[axis]);
        }
        if (outputNorm == 0) return null;
        for (int axis = 0; axis < dimensions; axis++) result[axis] /= outputNorm;
        return result;
    }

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
