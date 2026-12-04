namespace emon.FinancialMarks;

using System.Collections.Generic;
using System.Globalization;
using System.Text;

internal static class Labels {
    internal const int Limit = 120;

    internal static int ScalarCount(string text) {
        int length = 0;
        foreach (Rune _ in text.EnumerateRunes()) length++;
        return length;
    }

    internal static bool HasLetter(string text) {
        foreach (Rune rune in text.EnumerateRunes()) {
            if (Rune.IsLetter(rune)) return true;
        }
        return false;
    }

    private static bool IsWord(Rune rune) => Rune.IsLetterOrDigit(rune) || Rune.GetUnicodeCategory(rune) is
        UnicodeCategory.LetterNumber or UnicodeCategory.OtherNumber or UnicodeCategory.NonSpacingMark or
        UnicodeCategory.SpacingCombiningMark or UnicodeCategory.EnclosingMark;

    private static bool IsEastAsian(Rune rune) => rune.Value is
        >= 0x3040 and <= 0x30ff or >= 0x3400 and <= 0x9fff or >= 0x20000 and <= 0x3134f;

    internal static string Normalize(string text) {
        var result = new List<Rune>(text.Length);
        foreach (Rune rune in text.Normalize(NormalizationForm.FormKC).EnumerateRunes()) {
            if (CaseFold.Overrides.TryGetValue(rune.Value, out string? map)) {
                foreach (Rune folded in map.EnumerateRunes()) AppendWordScalar(result, folded);
            } else {
                AppendWordScalar(result, Rune.ToLowerInvariant(rune));
            }
        }
        var normalized = new StringBuilder();
        int count = result.Count;
        if (count > 0 && result[count - 1].Value == ' ') count--;
        for (int i = 0; i < count; i++) normalized.Append(result[i].ToString());
        return normalized.ToString();
    }

    private static void AppendWordScalar(List<Rune> result, Rune rune) {
        int n = result.Count;
        if (IsWord(rune)) {
            if (n >= 2 && result[n - 1].Value == ' ' && IsEastAsian(rune) && IsEastAsian(result[n - 2])) {
                result.RemoveAt(n - 1);
            }
            result.Add(rune);
        } else if (n > 0 && result[n - 1].Value != ' ') {
            result.Add(new Rune(' '));
        }
    }

    internal static Dictionary<int, int> Features(string text, int buckets) {
        var counts = new Dictionary<int, int>();
        if (ScalarCount(text) > Limit) return counts;
        string normalized = Normalize(text);
        if (normalized.Length == 0) return counts;
        var seen = new HashSet<string>();
        void Add(string key) {
            if (!seen.Add(key)) return;
            uint hash = Blake2s.Hash32(Encoding.UTF8.GetBytes(key));
            int bucket = (int)(hash & (uint)(buckets - 1));
            counts.TryGetValue(bucket, out int count);
            counts[bucket] = count + (hash >> 31 == 1 ? 1 : -1);
        }
        string[] words = normalized.Split(' ');
        for (int i = 0; i < words.Length; i++) {
            Add("w:" + words[i]);
            if (i > 0) Add("p:" + words[i-1] + " " + words[i]);
            string padded = "^" + words[i] + "$";
            var offsets = new List<int> { 0 };
            foreach (Rune rune in padded.EnumerateRunes()) offsets.Add(offsets[^1] + rune.Utf16SequenceLength);
            for (int size = 2; size <= 4; size++) {
                for (int start = 0; start + size < offsets.Count; start++) {
                    Add("c:" + padded[offsets[start]..offsets[start + size]]);
                }
            }
        }
        return counts;
    }
}
