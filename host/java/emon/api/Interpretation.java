package emon.api;

import emon.Port;
import java.nio.charset.StandardCharsets;
import java.util.List;

/** Semantic annotations for normalized OCR, independent of the OCR provider. */
public final class Interpretation {
    private Interpretation() {}

    /** Page starts at one. The box uses top-left page centipoints. */
    public record Observation(String text, int page, int line, int left, int top,
                              int right, int bottom, int confidence, int run, boolean sealStrip) {}

    /** Alternating descriptions and prices, then subtotal amount, total label and total amount.
     * Dimensions use centipoints. The subtotal label is an original word index. */
    public record PurchaseReread(int width, int height, int subtotalWord, List<Observation> crops) {}

    /** Word IDs in annotations index sourceIds. Sources are primary words followed by crops. */
    public record Result(String annotations, boolean applied, int[] sourceIds, int[] displacedIds) {}

    private static Port.Cells text(String value, int limit) {
        if (value == null || value.length() > limit || value.getBytes(StandardCharsets.UTF_8).length > limit)
            throw new IllegalArgumentException("Invalid dictionary or locale length");
        Port.Cells c = Port.newCells();
        value.codePoints().forEach(cp -> Port.cellsPush(c, cp));
        return c;
    }

    private static Port.Cells tape(List<Observation> words, Port.Cells letters) {
        Port.Cells data = Port.newCells();
        int i = 0;
        for (Observation w : words) {
            if (w == null || w.text() == null || w.text().length() > 2048) return null;
            String s = w.text();
            int size = s.codePointCount(0, s.length());
            if (Port.cellsLen(data) + 10 + size > 262144) return null;
            Port.cellsPush(data, w.page());
            Port.cellsPush(data, w.line());
            Port.cellsPush(data, w.left());
            Port.cellsPush(data, w.top());
            Port.cellsPush(data, w.right());
            Port.cellsPush(data, w.bottom());
            Port.cellsPush(data, w.confidence());
            Port.cellsPush(data, w.run());
            Port.cellsPush(data, w.sealStrip() ? 1 : 0);
            Port.cellsPush(data, size);
            int count = 0;
            for (int j = 0; j < s.length();) {
                int cp = s.codePointAt(j);
                Port.cellsPush(data, cp);
                if (letters != null && Character.isLetter(cp)) count++;
                j += Character.charCount(cp);
            }
            if (letters != null && i % 2 == 0 && i < words.size() - 3) Port.cellsPush(letters, count);
            i++;
        }
        return data;
    }

    /** Pass an empty locale guess if unknown and null for ordinary interpretation.
     * Invalid optional proposals fall back to the primary reading. No OCR is requested. */
    public static Result interpretOcr(List<Observation> words, String pack, String localeGuess, PurchaseReread proposal) {
        Port.Cells input = words.size() <= 8192 ? tape(words, null) : null;
        if (input == null) throw new IllegalArgumentException("Invalid OCR input");
        Port.Cells letters = Port.newCells(), extra = Port.newCells();
        int sub = 0, width = 0, height = 0;
        if (proposal != null && proposal.crops() != null && proposal.crops().size() <= 31) {
            Port.Cells crops = tape(proposal.crops(), letters);
            if (crops != null) {
                extra = crops;
                sub = proposal.subtotalWord();
                width = proposal.width();
                height = proposal.height();
            }
        }
        Port.Cells ids = Port.newCells(), displaced = Port.newCells();
        StringBuilder out = new StringBuilder();
        int status = emon.Recovery.rcInterpret(out, input, text(pack, 4194304), text(localeGuess, 32),
                extra, letters, sub, width, height, ids, displaced);
        if (status < 0) throw new IllegalArgumentException("Invalid word observation or dictionary");
        return new Result(out.toString(), status == 1, Port.cellsVec(ids), Port.cellsVec(displaced));
    }

    public record Resolution(Model document, String index) {
        public String toJson() {
            return "{\"document\":" + document.toJson(new Options.Json()) + ",\"index\":" + index + "}";
        }
    }

    static final class Request {
        final Port.Cells pack, guess;
        final Port.Cells boxes = Port.newCells(), extra = Port.newCells();
        final StringBuilder index = new StringBuilder();
        Request(String pack, String guess) {
            this.pack = text(pack, 4194304);
            this.guess = text(guess, 32);
        }
    }
}
