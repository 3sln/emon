namespace emon.Api;

#nullable enable annotations

using System;
using System.Linq;
using System.Text;

/// <summary>The host boundary of kin's Q24/Q30 label scorer.</summary>
public sealed class LabelScorer {
    public const double Q30 = 1073741824.0;
    private const double Q24 = 16777216.0;
    private readonly int buckets;
    private readonly int[] parameters;
    private readonly byte[] weights;

    public LabelScorer(int buckets, byte[] weights, double[] scales, double[] bias) {
        if (buckets < 1 || buckets > 65536 || (buckets & (buckets - 1)) != 0 ||
            scales.Length < 1 || scales.Length > 256 || scales.Length != bias.Length ||
            weights.Length != buckets * scales.Length) throw new ArgumentException("Invalid projection shape");
        this.buckets = buckets;
        this.weights = (byte[])weights.Clone();
        parameters = new int[scales.Length * 2];
        double largest = scales.Max();
        for (int i = 0; i < scales.Length; i++) {
            double scale = scales[i] / largest;
            double offset = bias[i] / largest;
            if (!double.IsFinite(scales[i]) || scales[i] <= 0 || !(scale >= 1.0 / 4096 && scale <= 1))
                throw new FormatException($"manifest weight_scales[{i}] outside fixed-point profile");
            if (!(Math.Abs(offset) <= int.MaxValue / Q24))
                throw new FormatException($"manifest bias[{i}] outside fixed-point profile");
            parameters[i * 2] = (int)Math.Round(scale * Q24, MidpointRounding.AwayFromZero);
            parameters[i * 2 + 1] = (int)Math.Round(offset * Q24, MidpointRounding.AwayFromZero);
        }
    }

    private static Port.Cells Cells(int[] values) {
        var cells = new Port.Cells();
        foreach (int value in values) Port.CellsPush(cells, value);
        return cells;
    }

    public int Dimensions => parameters.Length / 2;

    public int[] Vectors(string? text, bool ocrFold) {
        if (text == null) return Array.Empty<int>();
        var source = Cells(text.EnumerateRunes().Take(121).Select(rune => rune.Value).ToArray());
        var parameters = Cells(this.parameters);
        var output = new Port.Cells();
        var pairs = new Port.Cells();
        var words = new Port.Cells();
        var work = new Port.Cells();
        if (ocrFold) {
            emon.Labelembed.LeCandidate(source, 0, Port.CellsLen(source), buckets, weights, parameters, Dimensions, output,
                new Port.Cells(), new Port.Cells(), pairs, words, work);
        } else {
            emon.Labelembed.LeEmbed(source, 0, Port.CellsLen(source), buckets, weights, parameters, Dimensions,
                output, pairs, words, work);
        }
        var result = new int[Port.CellsLen(output)];
        for (int i = 0; i < result.Length; i++) result[i] = Port.CellsAt(output, i);
        return result;
    }

    public static double Cosine(int[] vectors, int[] term) {
        if (term.Length == 0 || term.Length > 256 || vectors.Length == 0 || vectors.Length % term.Length != 0)
            return double.NaN;
        return emon.Labelembed.LeMaxCosine(Cells(vectors), 0, vectors.Length / term.Length,
            Cells(term), 0, term.Length) / Q30;
    }
}
