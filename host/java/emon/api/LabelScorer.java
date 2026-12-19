package emon.api;

import emon.Labelembed;
import emon.Port;
import java.util.Arrays;

/** The host boundary of kin's Q24/Q30 label scorer. */
public final class LabelScorer {
    public static final double Q30 = 1073741824.0;
    private static final double Q24 = 16777216.0;
    private final int buckets;
    private final int[] parameters;
    private final byte[] weights;

    public LabelScorer(int buckets, byte[] weights, double[] scales, double[] bias) {
        if (buckets < 1 || buckets > 65536 || Integer.bitCount(buckets) != 1
            || scales.length < 1 || scales.length > 256 || scales.length != bias.length
            || weights.length != buckets * scales.length) throw new IllegalArgumentException("Invalid projection shape");
        this.buckets = buckets;
        this.weights = weights.clone();
        parameters = new int[scales.length * 2];
        double largest = Arrays.stream(scales).max().orElseThrow();
        for (int i = 0; i < scales.length; i++) {
            double scale = scales[i] / largest;
            double offset = bias[i] / largest;
            if (!Double.isFinite(scales[i]) || scales[i] <= 0 || !(scale >= 1.0 / 4096 && scale <= 1))
                throw new IllegalArgumentException("manifest weight_scales[" + i + "] outside fixed-point profile");
            if (!(Math.abs(offset) <= Integer.MAX_VALUE / Q24))
                throw new IllegalArgumentException("bias[" + i + "] outside fixed-point profile");
            parameters[i * 2] = round(scale * Q24);
            parameters[i * 2 + 1] = round(offset * Q24);
        }
    }

    private static int round(double value) {
        return (int) Math.copySign(Math.round(Math.abs(value)), value);
    }

    private static Port.Cells cells(int[] values) {
        var cells = new Port.Cells();
        for (int value : values) Port.cellsPush(cells, value);
        return cells;
    }

    public int dimensions() { return parameters.length / 2; }

    public int[] vectors(String text, boolean ocrFold) {
        if (text == null) return new int[0];
        var source = cells(text.codePoints().limit(121).toArray());
        int n = Port.cellsLen(source);
        var params = cells(parameters);
        var out = new Port.Cells();
        var pairs = new Port.Cells();
        var words = new Port.Cells();
        var work = new Port.Cells();
        if (ocrFold) {
            Labelembed.leCandidate(source, 0, n, buckets, weights, params, dimensions(), out,
                new Port.Cells(), new Port.Cells(), pairs, words, work);
        } else {
            Labelembed.leEmbed(source, 0, n, buckets, weights, params, dimensions(), out, pairs, words, work);
        }
        int[] result = new int[Port.cellsLen(out)];
        for (int i = 0; i < result.length; i++) result[i] = Port.cellsAt(out, i);
        return result;
    }

    public static double cosine(int[] vectors, int[] term) {
        if (term.length == 0 || term.length > 256 || vectors.length == 0 || vectors.length % term.length != 0)
            return Double.NaN;
        return Labelembed.leMaxCosine(cells(vectors), 0, vectors.length / term.length,
            cells(term), 0, term.length) / Q30;
    }
}
