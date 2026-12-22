// A READING FOR AN ADAPTER THAT IS APP CODE (DEVLOG D935). The OIL answer record is kin's; an app's adapter, for example one that calls a cloud OCR service, says what it read as words in
// lines and this builds the record through kin's own builders, so the registry's checks (`oil-record-check-bitmap`, `ad-answer-check`) hold it as they hold a library's.

namespace emon.Api;

using System;
using System.Collections.Generic;

/// <summary>One recognised word: its text, its box in the pixels of the bitmap the request named and its confidence, 0 to 1000 (-1 when the engine has none).</summary>
public sealed record ReadWord(string Text, int X, int Y, int W, int H, int Conf);

public static class Readings {
    /// <summary>The answer to req: one block of one line for each element of lines, in reading order, its words left to right. No lines is a page the engine read and found blank, which is an
    /// answer; an engine that could not read says so with a Reading of status <see cref="IAdapter.Failed"/> and a reason instead, and the page is unread.</summary>
    public static Reading Lines(emon.Planrun.Request req, IEnumerable<IReadOnlyList<ReadWord>> lines) {
        emon.Port.Cells c = emon.Port.NewCells();
        int at = emon.Oil.OilTessBegin(c, req.Id(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
        var rows = new List<IReadOnlyList<ReadWord>>();
        foreach (IReadOnlyList<ReadWord> words in lines) {
            if (words.Count == 0) continue;
            int x0 = int.MaxValue, y0 = int.MaxValue, x1 = int.MinValue, y1 = int.MinValue;
            foreach (ReadWord w in words) {
                x0 = Math.Min(x0, w.X);
                y0 = Math.Min(y0, w.Y);
                x1 = Math.Max(x1, w.X + w.W);
                y1 = Math.Max(y1, w.Y + w.H);
            }
            emon.Oil.OilTessBlock(c, at, x0, y0, x1 - x0, y1 - y0, -1, 0, 0, 0, 0);
            rows.Add(words);
        }
        foreach (var words in rows) emon.Adapters.AdReadingLine(c, at, words.Count);
        int n = 0;
        foreach (var words in rows) {
            foreach (ReadWord w in words) {
                int wi = emon.Oil.OilWord(c, at, w.X, w.Y, w.W, w.H, n, w.Conf, 0, 0, -1, 1);
                foreach (System.Text.Rune r in w.Text.EnumerateRunes()) emon.Oil.OilWordCp(c, at, wi, r.Value);
            }
            n++;
        }
        emon.Oil.OilEnd(c, at);
        return new Reading { Rec = emon.Port.CellsVec(c) };
    }

    /// <summary>The capabilities <see cref="Lines"/> answers declare. An adapter that answers with it registers `Caps = Readings.Caps()`: an answer is held to what its adapter registered.</summary>
    public static int Caps() {
        emon.Port.Cells c = emon.Port.NewCells();
        int at = emon.Oil.OilTessBegin(c, 0, 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
        return emon.Oil.OilGet(c, at, emon.Oil.OhCaps());
    }

    /// <summary>The image an `ocr` request asks to have read (null when it names none): 1 channel (grey) or 3 (RGB), `D` tightly packed.</summary>
    public static emon.Port.Bitmap Bitmap(emon.Planrun.Request req, Dictionary<int, emon.Port.Bitmap> bitmaps) =>
        bitmaps.TryGetValue(req.Field(emon.Plan.OcBitmap()), out emon.Port.Bitmap b) ? b : null;
}
