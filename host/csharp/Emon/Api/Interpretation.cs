namespace emon.Api;
#nullable enable annotations

using System;
using System.Collections.Generic;
using System.Text;

/// <summary>Semantic annotations for normalized OCR, independent of the OCR provider.</summary>
public static class Interpretation {
    /// <summary>Page starts at one. The box uses top-left page centipoints.</summary>
    public sealed record Observation(string Text, int Page, int Line, int Left, int Top,
                                     int Right, int Bottom, int Confidence, int Run, bool SealStrip);

    /// <summary>Alternating descriptions and prices, then subtotal amount, total label and total amount.
    /// Dimensions use centipoints. The subtotal label is an original word index.</summary>
    public sealed record PurchaseReread(int Width, int Height, int SubtotalWord, IReadOnlyList<Observation> Crops);

    /// <summary>Word IDs in Annotations index SourceIds. Sources are primary words followed by crops.</summary>
    public sealed record Result(string Annotations, bool Applied, int[] SourceIds, int[] DisplacedIds);

    private static Port.Cells Text(string value, int limit) {
        if (value.Length > limit || Encoding.UTF8.GetByteCount(value) > limit)
            throw new ArgumentException("Invalid dictionary or locale length");
        var c = Port.NewCells();
        foreach (Rune r in value.EnumerateRunes()) Port.CellsPush(c, r.Value);
        return c;
    }

    private static Port.Cells? Tape(IReadOnlyList<Observation> words, Port.Cells? letters) {
        var data = Port.NewCells();
        for (int i = 0; i < words.Count; i++) {
            var w = words[i];
            if (w?.Text == null || w.Text.Length > 2048) return null;
            Port.CellsPush(data, w.Page);
            Port.CellsPush(data, w.Line);
            Port.CellsPush(data, w.Left);
            Port.CellsPush(data, w.Top);
            Port.CellsPush(data, w.Right);
            Port.CellsPush(data, w.Bottom);
            Port.CellsPush(data, w.Confidence);
            Port.CellsPush(data, w.Run);
            Port.CellsPush(data, w.SealStrip ? 1 : 0);
            int at = Port.CellsLen(data), count = 0;
            Port.CellsPush(data, 0);
            for (int j = 0; j < w.Text.Length;) {
                if (!Rune.TryGetRuneAt(w.Text, j, out Rune r)) return null;
                Port.CellsPush(data, r.Value);
                if (letters != null && Rune.IsLetter(r)) count++;
                j += r.Utf16SequenceLength;
            }
            if (Port.CellsLen(data) > 262144) return null;
            Port.CellsSet(data, at, Port.CellsLen(data) - at - 1);
            if (letters != null && i % 2 == 0 && i < words.Count - 3) Port.CellsPush(letters, count);
        }
        return data;
    }

    /// <summary>Pass an empty locale guess if unknown. Invalid optional proposals fall back
    /// to the primary reading. No OCR is requested.</summary>
    public static Result InterpretOcr(IReadOnlyList<Observation> words, string pack, string localeGuess = "",
                                      PurchaseReread? proposal = null) {
        var input = words.Count <= 8192 ? Tape(words, null) : null;
        if (input == null) throw new ArgumentException("Invalid OCR input");
        var letters = Port.NewCells();
        var extra = Port.NewCells();
        int sub = 0, width = 0, height = 0;
        if (proposal?.Crops != null && proposal.Crops.Count <= 31 && Tape(proposal.Crops, letters) is { } crops) {
            extra = crops;
            sub = proposal.SubtotalWord;
            width = proposal.Width;
            height = proposal.Height;
        }
        var ids = Port.NewCells();
        var displaced = Port.NewCells();
        var output = new StringBuilder();
        int status = emon.Recovery.RcInterpret(output, input, Text(pack, 4194304), Text(localeGuess, 32),
            extra, letters, sub, width, height, ids, displaced);
        if (status < 0) throw new ArgumentException("Invalid word observation or dictionary");
        return new Result(output.ToString(), status == 1, Port.CellsVec(ids), Port.CellsVec(displaced));
    }

    public sealed record Resolution(Model Document, string Index) {
        public string ToJson() => "{\"document\":" + Document.ToJson(new Options.Json()) + ",\"index\":" + Index + "}";
    }

    internal sealed class Request {
        internal readonly Port.Cells Pack, Guess;
        internal readonly Port.Cells Boxes = Port.NewCells(), Extra = Port.NewCells();
        internal readonly StringBuilder Index = new StringBuilder();
        internal Request(string pack, string guess) {
            Pack = Text(pack, 4194304);
            Guess = Text(guess, 32);
        }
    }
}
