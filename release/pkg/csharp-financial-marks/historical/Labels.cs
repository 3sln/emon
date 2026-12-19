namespace emon.FinancialMarks;

using System.Collections.Generic;
using System.Linq;
using System.Text;

internal static class Labels {
    internal const int Limit = 120;
    internal static int ScalarCount(string text) => text.EnumerateRunes().Count();
    internal static bool HasLetter(string text) => text.EnumerateRunes().Any(Rune.IsLetter);

    private static Port.Cells CodePoints(string text, int limit) {
        var cells = new Port.Cells();
        foreach (Rune rune in text.EnumerateRunes().Take(limit)) Port.CellsPush(cells, rune.Value);
        return cells;
    }

    internal static string Normalize(string text) {
        var source = CodePoints(text, int.MaxValue);
        var output = new Port.Cells();
        Labelembed.LeNormalize(source, 0, Port.CellsLen(source), output, new Port.Cells());
        var normalized = new StringBuilder();
        for (int i = 0; i < Port.CellsLen(output); i++) normalized.Append(char.ConvertFromUtf32(Port.CellsAt(output, i)));
        return normalized.ToString();
    }

    internal static Dictionary<int, int> Features(string text, int buckets) {
        var source = CodePoints(text, Limit + 1);
        var output = new Port.Cells();
        Labelembed.LeFeatures(source, 0, Port.CellsLen(source), buckets, output, new Port.Cells(), new Port.Cells());
        var features = new Dictionary<int, int>();
        for (int i = 0; i < Port.CellsLen(output); i += 2) features.Add(Port.CellsAt(output, i), Port.CellsAt(output, i + 1));
        return features;
    }
}

internal static class Blake2s {
    internal static uint Hash32(byte[] bytes) {
        var cells = new Port.Cells();
        foreach (byte value in bytes) Port.CellsPush(cells, value);
        return unchecked((uint)Labelembed.LeBlake2s32(cells, 0, bytes.Length));
    }
}
