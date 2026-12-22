// A READING FOR AN ADAPTER THAT IS APP CODE (DEVLOG D935). The OIL answer record is kin's; an app's adapter, for example one that calls a cloud OCR service, says what it read as words
// in lines and this builds the record through kin's own builders, so the registry's checks (`oil-record-check-bitmap`, `ad-answer-check`) hold it as they hold a library's.

package emon.api;

import emon.Planrun;
import emon.Port;
import java.util.List;
import java.util.Map;

public final class Readings {
    private Readings() {}

    /** One recognised word: its text, its box in the pixels of the bitmap the request named and its confidence, 0 to 1000 (-1 when the engine has none). */
    public record Word(String text, int x, int y, int w, int h, int conf) {}

    /**
     * The answer to req: one block of one line for each element of lines, in reading order, its words left to right. No lines is a page the engine read and found blank, which is an
     * answer; an engine that could not read says so with a Reading of status FAILED and a reason instead, and the page is unread.
     */
    public static OcrEngines.Reading lines(Planrun.Request req, List<List<Word>> lines) {
        Port.Cells c = Port.newCells();
        int at = emon.Oil.oilTessBegin(c, req.id(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
        for (List<Word> words : lines) {
            if (words.isEmpty()) {
                continue;
            }
            int x0 = Integer.MAX_VALUE, y0 = Integer.MAX_VALUE, x1 = Integer.MIN_VALUE, y1 = Integer.MIN_VALUE;
            for (Word w : words) {
                x0 = Math.min(x0, w.x());
                y0 = Math.min(y0, w.y());
                x1 = Math.max(x1, w.x() + w.w());
                y1 = Math.max(y1, w.y() + w.h());
            }
            emon.Oil.oilTessBlock(c, at, x0, y0, x1 - x0, y1 - y0, -1, 0, 0, 0, 0);
        }
        for (List<Word> words : lines) {
            if (!words.isEmpty()) emon.Adapters.adReadingLine(c, at, words.size());
        }
        int n = 0;
        for (List<Word> words : lines) {
            if (words.isEmpty()) continue;
            for (Word w : words) {
                int wi = emon.Oil.oilWord(c, at, w.x(), w.y(), w.w(), w.h(), n, w.conf(), 0, 0, -1, 1);
                w.text().codePoints().forEach(cp -> emon.Oil.oilWordCp(c, at, wi, cp));
            }
            n++;
        }
        emon.Oil.oilEnd(c, at);
        OcrEngines.Reading r = new OcrEngines.Reading();
        r.rec = Port.cellsVec(c);
        return r;
    }

    /** The capabilities `lines` answers declare. An adapter that answers with it registers `info.caps = Readings.caps()`: an answer is held to what its adapter registered. */
    public static int caps() {
        Port.Cells c = Port.newCells();
        int at = emon.Oil.oilTessBegin(c, 0, 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
        return emon.Oil.oilGet(c, at, emon.Oil.ohCaps());
    }

    /** The image an `ocr` request asks to have read (null when it names none): 1 channel (grey) or 3 (RGB), `d` tightly packed. */
    public static Port.Bitmap bitmap(Planrun.Request req, Map<Integer, Port.Bitmap> bitmaps) {
        return bitmaps.get(req.field(emon.Plan.ocBitmap()));
    }
}
