package emon.marks.financial;

import emon.Labelembed;
import emon.Port;
import java.util.LinkedHashMap;
import java.util.Map;

final class LabelFeatures {
    static final int LABEL_LIMIT = 120;

    private static Port.Cells text(String value, int max) {
        var cells = new Port.Cells();
        value.codePoints().limit(max).forEach(cp -> Port.cellsPush(cells, cp));
        return cells;
    }

    static String normalize(String value) {
        var source = text(value, Integer.MAX_VALUE);
        var output = new Port.Cells();
        Labelembed.leNormalize(source, 0, Port.cellsLen(source), output, new Port.Cells());
        var normalized = new StringBuilder();
        for (int i = 0; i < Port.cellsLen(output); i++) normalized.appendCodePoint(Port.cellsAt(output, i));
        return normalized.toString();
    }

    static Map<Integer, Integer> featureCounts(String value, int buckets) {
        var source = text(value, LABEL_LIMIT + 1);
        var output = new Port.Cells();
        Labelembed.leFeatures(source, 0, Port.cellsLen(source), buckets, output, new Port.Cells(), new Port.Cells());
        var features = new LinkedHashMap<Integer, Integer>();
        for (int i = 0; i < Port.cellsLen(output); i += 2) features.put(Port.cellsAt(output, i), Port.cellsAt(output, i + 1));
        return features;
    }
}
