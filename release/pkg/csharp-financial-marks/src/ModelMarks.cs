namespace emon.FinancialMarks;

using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using emon.Api;

using static emon.FinancialMarks.JsonFields;

internal static class ModelMarks {
    internal static readonly Regex Identifier = new Regex(@"\A[A-Za-z0-9][A-Za-z0-9._:/-]*\z");
    private static readonly Regex ModelVersion = new Regex(@"\A1\.(0|[1-9][0-9]*)\z");

    internal static void ValidateSource(string source) {
        ArgumentNullException.ThrowIfNull(source);
        if (!Identifier.IsMatch(source)) throw new ArgumentException("Invalid financial mark source identifier.", nameof(source));
    }

    internal static IReadOnlyList<Mark> Build(string modelJson, string source, Func<string, IEnumerable<(string Tag, double? Confidence, string? Term)>> matchLabels, ILookup<int, MarkCandidate>? live = null) {
        ArgumentNullException.ThrowIfNull(modelJson);
        using JsonDocument document = JsonDocument.Parse(modelJson);
        JsonElement root = document.RootElement;
        JsonElement body = Field(root, "body");
        if (AsString(Field(root, "emon")) is not string version || !ModelVersion.IsMatch(version)
            || AsString(Field(body, "kind")) != "document") {
            throw new FormatException("Annotation requires a Model 1.x JSON document.");
        }
        var output = new List<Mark>();
        AppendMarks(body, output, true, source, matchLabels, live);
        if (Field(root, "furniture") is { ValueKind: JsonValueKind.Array } furniture) {
            foreach (JsonElement node in furniture.EnumerateArray()) AppendMarks(node, output, false, source, matchLabels, null);
        }
        return output;
    }

    private static void AppendMarks(JsonElement root, List<Mark> output, bool recognize, string source,
        Func<string, IEnumerable<(string Tag, double? Confidence, string? Term)>> matchLabels, ILookup<int, MarkCandidate>? live) {
        var pending = new Stack<JsonElement>();
        pending.Push(root);
        while (pending.TryPop(out JsonElement node)) {
            if (Field(node, "children") is { ValueKind: JsonValueKind.Array } children) {
                for (int i = children.GetArrayLength() - 1; i >= 0; i--) pending.Push(children[i]);
            }
            if (AsInt(Field(node, "id")) is not int id
                || AsString(Field(node, "kind")) is not string kind || kind is not ("heading" or "paragraph" or "cell" or "term" or "definition")) continue;
            var next = new List<Mark>();
            if (Field(node, "marks") is { ValueKind: JsonValueKind.Array } previous) {
                foreach (JsonElement item in previous.EnumerateArray()) {
                    string? owner = AsString(Field(item, "source"));
                    if (recognize && owner == source) continue;
                    string? tag = AsString(Field(item, "tag"));
                    if (tag == null || owner == null || AsInt(Field(item, "start")) is not int start
                        || AsInt(Field(item, "length")) is not int length) {
                        throw new FormatException("Invalid existing Model mark.");
                    }
                    next.Add(new Mark(id, start, length, tag, owner, AsNumber(Field(item, "confidence")), AsString(Field(item, "term"))));
                }
            }
            if (recognize && AsString(Field(node, "text")) is string text) {
                var spans = live != null ? live[id] : Model.SavedMarkCandidates(id, text,
                    TextBreaks(Field(node, "textBreaks")), Geometry(Field(node, "lines"), 2), Geometry(Field(node, "at"), 0), kind == "cell");
                foreach (MarkCandidate span in spans) {
                    foreach (var match in matchLabels(span.Text)) next.Add(new Mark(id, span.Start, span.Length, match.Tag, source, match.Confidence, match.Term));
                }
            }
            output.AddRange(next.OrderBy(mark => mark.Start));
        }
    }

    private static IReadOnlyList<int> Geometry(JsonElement field, int pageColumn) {
        if (field.ValueKind != JsonValueKind.Array) return Array.Empty<int>();
        var cells = new List<int>();
        foreach (JsonElement row in field.EnumerateArray()) {
            if (row.ValueKind != JsonValueKind.Array || row.GetArrayLength() != pageColumn + 5) return Array.Empty<int>();
            int col = 0;
            foreach (JsonElement entry in row.EnumerateArray()) {
                if (AsNumber(entry) is not double n) return Array.Empty<int>();
                double value = col++ <= pageColumn ? n : Math.Round(n * 100, MidpointRounding.AwayFromZero);
                if (!(value >= int.MinValue && value <= int.MaxValue) || value != (int)value) return Array.Empty<int>();
                cells.Add((int)value);
            }
        }
        return cells;
    }

    private static IReadOnlyList<int> TextBreaks(JsonElement field) {
        if (field.ValueKind != JsonValueKind.Array) return Array.Empty<int>();
        var breaks = new List<int>(field.GetArrayLength());
        foreach (JsonElement value in field.EnumerateArray()) {
            if (AsNumber(value) is not double offset || offset < int.MinValue || offset > int.MaxValue || offset != (int)offset) {
                return Array.Empty<int>();
            }
            breaks.Add((int)offset);
        }
        return breaks;
    }
}
