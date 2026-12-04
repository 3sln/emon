namespace emon.FinancialMarks;

using System;
using System.Buffers;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

internal readonly record struct LabelSpan(string Text, int Start, int Length);

internal static class Candidates {
    private const int SegmentLimit = 16;
    private const int SeparatorLimit = 8;
    private const string Space = @"[\u0009-\u000D\u0020\p{Zs}\u2028\u2029\uFEFF]";
    private const string Currency = "(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)";
    private const string CurrencyHint = @"\(" + Space + "*" + Currency + @"\.?" + Space + @"*\)";
    private const string Amount = @"[+−-]?\p{Nd}+(?:[.,\u00A0\u202F ]\p{Nd}{3})*(?:" + Space + "*[.,]" + Space + @"*\p{Nd}{1,3})?";
    private const RegexOptions CaseIndependent = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;

    private static readonly Regex Lines = new Regex(@"[^\r\n]+");
    private static readonly Regex LabeledAmount = new Regex(
        @"\A([^\u2028\u2029]*?)(?:" + Space + "+(?:(?:" + Currency + @"\.?|" + CurrencyHint + ")" + Space + "*)?|"
        + Space + @"*\p{Sc}" + Space + "*)" + Amount + "(?:" + Space + @"*\p{Sc}|" + Space + "+" + Currency + @"\.?)?\z",
        CaseIndependent);
    private static readonly Regex TrailingHint = new Regex(Space + "+" + CurrencyHint + @"\z", CaseIndependent);
    private static readonly Regex Reference = new Regex(@"(?<![^ \t])([\p{L}\p{N}./:-]+)[ \t]+(?=[ \t—–|]*\p{L})");
    private static readonly Regex Number = new Regex(@"\p{N}");

    internal static IEnumerable<LabelSpan> In(string text) => InFragment(text, 0);

    internal static IEnumerable<LabelSpan> In(string text, IReadOnlyList<int> breaks, bool cell = false) {
        bool equals = text.Contains('=');
        Rune[]? runes = breaks.Count == 0 ? null : text.EnumerateRunes().ToArray();
        if (runes != null && !ValidBreaks(breaks, runes.Length)) runes = null;
        if (runes == null && !equals) return In(text);
        var spans = new List<LabelSpan>(In(text));
        List<LabelSpan>? suffix = null;
        if (runes != null && cell && !text.Contains('\r') && !text.Contains('\n') && QuantityLabelStart(runes) == breaks[0]) {
            int labelStart = breaks[0];
            suffix = new List<LabelSpan>(InFragment(Fragment(runes, labelStart, runes.Length), labelStart));
            foreach (LabelSpan span in suffix) {
                if (span.Start == labelStart) {
                    int end = span.Start + span.Length;
                    spans.RemoveAll(ordinary => ordinary.Start == 0 && ordinary.Length == end);
                }
            }
        }
        var seen = spans.Select(span => (span.Start, span.Length)).ToHashSet();
        if (equals) {
            AppendNew(spans, seen, EqualsLabels(text));
        }
        if (runes != null) {
            if (suffix != null) AppendNew(spans, seen, suffix);
            int start = 0;
            foreach (int end in breaks.Append(runes.Length)) {
                foreach (LabelSpan candidate in InFragment(Fragment(runes, start, end), start)) {
                    if (Anchored(candidate, runes, end) && seen.Add((candidate.Start, candidate.Length))) {
                        spans.Add(candidate);
                    }
                }
                start = end;
            }
            AppendNew(spans, seen, PairedLeadingLabels(runes, breaks));
        }
        return spans;
    }

    private static bool ValidBreaks(IReadOnlyList<int> breaks, int length) {
        int previous = 0;
        foreach (int offset in breaks) {
            if (offset <= previous || offset >= length) return false;
            previous = offset;
        }
        return true;
    }

    private static IEnumerable<LabelSpan> EqualsLabels(string text) {
        int scalar = 0, previousLine = 0;
        foreach (Match match in Lines.Matches(text)) {
            scalar += Labels.ScalarCount(text[previousLine..match.Index]);
            previousLine = match.Index;
            string line = match.Value;
            var fields = new List<LabelSpan>();
            int fieldStart = 0, cursor = 0, position = scalar, fieldCount = 0;
            for (int end = line.IndexOf('='); end >= 0; end = line.IndexOf('=', fieldStart)) {
                int left = fieldStart, right = end;
                while (left < right && line[left] is ' ' or '\t') left++;
                while (left < right && line[right - 1] is ' ' or '\t') right--;
                if (right < end && IsEqualsLabel(line.AsSpan(left, right - left))) {
                    fieldCount++;
                    string label = line[left..right];
                    position += Labels.ScalarCount(line[cursor..left]);
                    cursor = left;
                    int length = Labels.ScalarCount(label);
                    if (length <= Labels.Limit) fields.Add(new LabelSpan(label, position, length));
                }
                fieldStart = end + 1;
            }
            if (fieldCount >= 2) {
                foreach (LabelSpan field in fields) yield return field;
            }
        }
    }

    private static bool IsEqualsLabel(ReadOnlySpan<char> text) {
        int words = 0, letters = 0;
        foreach (Rune rune in text.EnumerateRunes()) {
            if (rune.Value is ' ' or '\t') {
                if (letters == 0) continue;
                if (++words > 3 || (words == 1 && letters < 2)) return false;
                letters = 0;
            } else if (IsLetterOrMark(rune)) {
                letters++;
            } else {
                return false;
            }
        }
        return letters >= (words == 0 ? 2 : 1);
    }

    private static IEnumerable<LabelSpan> PairedLeadingLabels(Rune[] runes, IReadOnlyList<int> breaks) {
        if (breaks.Count < 3) yield break;
        int second = breaks[0], tail = breaks[1];
        int firstEnd = ColumnLabelEnd(runes, 0, second);
        int secondEnd = ColumnLabelEnd(runes, second, tail);
        // A merged row of header text and structured values can still have two distinct leading labels.
        if (firstEnd < 0 || secondEnd < 0 || !HasHeaderValues(runes, tail)) yield break;
        yield return new LabelSpan(Fragment(runes, 0, firstEnd), 0, firstEnd);
        yield return new LabelSpan(Fragment(runes, second, secondEnd), second, secondEnd - second);
    }

    private static int ColumnLabelEnd(Rune[] runes, int start, int end) {
        while (end > start && runes[end - 1].Value is (' ' or '\t')) end--;
        if (end - start is < 2 or > 24) return -1;
        for (int i = start; i < end; i++) {
            if (!IsLetterOrMark(runes[i])) return -1;
        }
        return end;
    }

    private static bool HasHeaderValues(Rune[] runes, int position) {
        for (int word = 0; ; word++) {
            int start = position;
            while (position < runes.Length && position - start < 24 && IsLetterOrMark(runes[position])) position++;
            if (position - start < 2 || !TakeHorizontalSpace(runes, ref position) || position == runes.Length) return false;
            if (IsDigit(runes[position])) break;
            if (word == 5) return false;
        }
        for (int part = 0; part < 3; part++) {
            if (!TakeDigits(runes, ref position, 1, 4)) return false;
            if (part < 2 && (position == runes.Length || runes[position++].Value is not ('.' or '/' or '-'))) return false;
        }
        if (!TakeHorizontalSpace(runes, ref position) || !TakeDigits(runes, ref position, 1, 2)
            || position == runes.Length || runes[position++].Value != ':'
            || !TakeDigits(runes, ref position, 2, 2)) return false;
        if (position < runes.Length && runes[position].Value == ':') {
            position++;
            if (!TakeDigits(runes, ref position, 2, 2)) return false;
        }
        return TakeHorizontalSpace(runes, ref position) && position < runes.Length && IsDigit(runes[position]);
    }

    private static bool TakeHorizontalSpace(Rune[] runes, ref int position) {
        int start = position;
        while (position < runes.Length && runes[position].Value is (' ' or '\t')) position++;
        return position > start;
    }

    private static bool TakeDigits(Rune[] runes, ref int position, int min, int max) {
        int start = position;
        while (position < runes.Length && position - start < max && IsDigit(runes[position])) position++;
        return position - start >= min;
    }

    private static int QuantityLabelStart(Rune[] runes) {
        int digits = 0;
        while (digits < 2 && digits < runes.Length && IsDigit(runes[digits])) digits++;
        int start = digits;
        while (start < runes.Length && runes[start].Value is ' ' or '\t') start++;
        return digits > 0 && start > digits && start < runes.Length && Rune.IsLetter(runes[start]) ? start : -1;
    }

    private static void AppendNew(List<LabelSpan> spans, HashSet<(int, int)> seen, IEnumerable<LabelSpan> candidates) {
        foreach (LabelSpan candidate in candidates) {
            if (seen.Add((candidate.Start, candidate.Length))) spans.Add(candidate);
        }
    }

    private static bool Anchored(LabelSpan candidate, Rune[] runes, int end) {
        if (candidate.Text[^1] is ':' or '：' or '.' or '．') return true;
        int next = candidate.Start + candidate.Length;
        while (next < end && runes[next].Value is (' ' or '\t')) next++;
        return next < end && runes[next].Value is (':' or '：');
    }

    private static string Fragment(Rune[] runes, int start, int end) {
        var fragment = new StringBuilder(end - start);
        for (int i = start; i < end; i++) fragment.Append(runes[i].ToString());
        return fragment.ToString();
    }

    private static IEnumerable<LabelSpan> InFragment(string text, int scalarStart) {
        int lineStart = scalarStart, previousLine = 0;
        foreach (Match line in Lines.Matches(text)) {
            lineStart += Labels.ScalarCount(text[previousLine..line.Index]);
            previousLine = line.Index;
            int offset = 0, previous = -1;
            string value = line.Value;
            for (int i = 0; i < value.Length;) {
                Rune rune = ReadRune(value, i);
                bool canStart = i >= offset && IsDigit(rune) && (previous < 0 || !IsLetterOrNumber(ReadRune(value, previous)));
                int end = canStart ? StructuredRunEnd(value, i) : -1;
                if (end > i) {
                    if (Window(value, offset, i, lineStart, true) is LabelSpan label) yield return label;
                    if (SlashField(value, offset, i, lineStart) is LabelSpan field) yield return field;
                    offset = end;
                }
                previous = i;
                i += rune.Utf16SequenceLength;
            }
            if (Window(value, offset, value.Length, lineStart, false) is LabelSpan tail) yield return tail;
        }
    }

    private static LabelSpan? SlashField(string line, int offset, int end, int lineStart) {
        int position = end;
        TakeTrailingHorizontalSpace(line, offset, ref position);
        if (position > offset && line[position - 1] is (':' or '：')) {
            position--;
            TakeTrailingHorizontalSpace(line, offset, ref position);
        }
        int labelEnd = position;
        // Match the short label from the numeric run back to the spaced slash.
        for (int word = 0; word < 4; word++) {
            if (TakeRunesBack(line, offset, ref position, 24, IsLetterOrMark) < 2) return null;
            int labelStart = position;
            if (!TakeTrailingHorizontalSpace(line, offset, ref position) || position == offset) return null;
            if (line[position - 1] != '/') continue;
            position--;
            if (!TakeTrailingHorizontalSpace(line, offset, ref position)
                || TakeRunesBack(line, offset, ref position, 16, IsDigit) == 0) return null;
            if (position > offset && (line[position - 1] is ('/' or '.' or ':' or '-')
                || IsLetterOrNumber(RuneBefore(line, offset, position, out _)))) return null;
            string label = line[labelStart..labelEnd];
            return new LabelSpan(label, lineStart + Labels.ScalarCount(line[..labelStart]), Labels.ScalarCount(label));
        }
        return null;
    }

    private static bool TakeTrailingHorizontalSpace(string line, int offset, ref int position) {
        int end = position;
        while (position > offset && line[position - 1] is (' ' or '\t')) position--;
        return position < end;
    }

    private static int TakeRunesBack(string line, int offset, ref int position, int limit, Func<Rune, bool> accept) {
        int count = 0;
        while (position > offset && count < limit) {
            Rune rune = RuneBefore(line, offset, position, out int length);
            if (!accept(rune)) break;
            position -= length;
            count++;
        }
        return count;
    }

    private static Rune RuneBefore(string line, int offset, int position, out int length) =>
        Rune.DecodeLastFromUtf16(line.AsSpan(offset, position - offset), out Rune rune, out length) == OperationStatus.Done
            ? rune : Rune.ReplacementChar;

    // Delimit text at punctuated numeric runs. The run's contents are never interpreted or emitted.
    private static int StructuredRunEnd(string line, int start) {
        int position = DigitEnd(line, start);
        if (position >= line.Length) return -1;
        bool colonSeparated = line[position] == ':';
        int requiredSeparators = colonSeparated ? 1 : 2;
        int end = -1, separators = 0;
        while (separators < SeparatorLimit && position < line.Length
            && (colonSeparated ? line[position] == ':' : line[position] is '.' or '/' or '-')) {
            int next = DigitEnd(line, position + 1);
            if (next == position + 1) break;
            position = next;
            if (++separators < requiredSeparators) continue;
            if (IsRunEnd(line, position)) end = position;
            if (position < line.Length && line[position] is >= 'A' and <= 'Z' or >= 'a' and <= 'z') {
                int digits = DigitEnd(line, position + 1);
                if (digits == position + 1) continue;
                for (int i = 0; i < SeparatorLimit && digits < line.Length && line[digits] == ':'; i++) {
                    int nextDigits = DigitEnd(line, digits + 1);
                    if (nextDigits == digits + 1) break;
                    digits = nextDigits;
                    if (IsRunEnd(line, digits)) end = digits;
                }
            }
        }
        return end;
    }

    private static int DigitEnd(string line, int index) {
        for (int i = 0; i < SegmentLimit && index < line.Length; i++) {
            Rune rune = ReadRune(line, index);
            if (!IsDigit(rune)) break;
            index += rune.Utf16SequenceLength;
        }
        return index;
    }

    private static bool IsRunEnd(string line, int index) =>
        index == line.Length || (line[index] != ':' && !IsLetterOrNumber(ReadRune(line, index)));

    private static bool IsDigit(Rune rune) => Rune.GetUnicodeCategory(rune) == UnicodeCategory.DecimalDigitNumber;
    private static bool IsLetterOrNumber(Rune rune) => Rune.IsLetter(rune) || Rune.IsNumber(rune);
    private static bool IsLetterOrMark(Rune rune) => Rune.IsLetter(rune) || Rune.GetUnicodeCategory(rune) is
        UnicodeCategory.NonSpacingMark or UnicodeCategory.SpacingCombiningMark or UnicodeCategory.EnclosingMark;

    private static Rune ReadRune(string text, int index) =>
        Rune.DecodeFromUtf16(text.AsSpan(index), out Rune rune, out _) == OperationStatus.Done ? rune : Rune.ReplacementChar;

    private static bool IsSpace(char ch) => ch == '\uFEFF' || ch != '\u0085' && char.IsWhiteSpace(ch);

    private static LabelSpan? Window(string line, int offset, int end, int lineStart, bool beforeRun) {
        int start = offset;
        string window = line[offset..end];
        if (beforeRun) {
            foreach (Match reference in Reference.Matches(window)) {
                if (Number.IsMatch(reference.Groups[1].Value)) start = offset + reference.Index + reference.Length;
            }
            // A spaced dash can separate a printed label from the structured value.
            int position = end;
            if (TakeTrailingHorizontalSpace(line, start, ref position) && position > start && line[position - 1] is ('—' or '–')) {
                position--;
                if (TakeTrailingHorizontalSpace(line, start, ref position)) end = position;
            }
        }
        while (start < end && (IsSpace(line[start]) || ",;|·—–".Contains(line[start]))) start++;
        int colon = line.IndexOfAny(new[] { ':', '：' }, start, end - start);
        int stop = colon < 0 ? end : colon;
        while (stop > start && IsSpace(line[stop - 1])) stop--;
        if (stop - start > 304) return null;
        string label = line[start..stop];
        Match amount = LabeledAmount.Match(label);
        if (amount.Success) label = amount.Groups[1].Value;
        else if (colon >= 0) label = TrailingHint.Replace(label, "");
        int length = Labels.ScalarCount(label);
        if (length == 0 || length > Labels.Limit || !Labels.HasLetter(label)) return null;
        return new LabelSpan(label, lineStart + Labels.ScalarCount(line[..start]), length);
    }
}
