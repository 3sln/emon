package emon.marks.financial;

import emon.api.Model;
import emon.api.Options;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;

/** Optional financial annotation pass for a live Java SDK Model. */
public final class FinancialMarkAdapter {
    private static final Set<String> TEXT_KINDS = Set.of("heading", "paragraph", "cell", "term", "definition");

    private final Function<String, List<Recognition>> recognize;
    private final String source;

    FinancialMarkAdapter(String source, Function<String, List<String>> recognizeTags) {
        this(text -> recognizeTags.apply(text).stream().map(tag -> new Recognition(tag, null, null)).toList(), source);
    }

    static FinancialMarkAdapter scored(String source, Function<String, List<FinancialEmbeddingRecognizer.Match>> match) {
        return new FinancialMarkAdapter(text -> match.apply(text).stream()
            .map(found -> new Recognition(found.tag(), found.confidence(), found.term())).toList(), source);
    }

    private FinancialMarkAdapter(Function<String, List<Recognition>> recognize, String source) {
        if (source == null || !source.matches("[A-Za-z0-9][A-Za-z0-9._:/-]*")) {
            throw new IllegalArgumentException("invalid mark source identifier");
        }
        this.source = source;
        this.recognize = recognize;
    }

    /**
     * Discover printed labels and return a new Model with this source's body marks refreshed.
     * Existing marks from other sources are retained.
     */
    public Model annotate(Model model) {
        Map<Integer, List<Model.MarkCandidate>> candidates = new java.util.HashMap<>();
        for (var span : model.markCandidates()) candidates.computeIfAbsent(span.nodeId(), ignored -> new ArrayList<>()).add(span);
        return model.withMarks(marks(model.toJson(new Options.Json()), candidates));
    }

    /**
     * Build a mark for an app-supplied label span when it matches a single tag.
     * {@code start} is the label's Unicode-scalar offset in {@code nodeId}.
     */
    public Model.Mark recognize(int nodeId, int start, String label) {
        List<Model.Mark> matches = recognizeAll(nodeId, start, label);
        return matches.size() == 1 ? matches.getFirst() : null;
    }

    /** Return all marks matching a single app-supplied label span. */
    public List<Model.Mark> recognizeAll(int nodeId, int start, String label) {
        int length = label.codePointCount(0, label.length());
        return recognize.apply(label).stream()
            .map(found -> new Model.Mark(nodeId, start, length, found.tag(), source, found.confidence(), found.term())).toList();
    }

    // This canonical projection exposes the same block text, sibling order and existing marks as the JS adapter.
    List<Model.Mark> marks(String modelJson) {
        return marks(modelJson, null);
    }

    private List<Model.Mark> marks(String modelJson, Map<Integer, List<Model.MarkCandidate>> live) {
        Map<?, ?> document = (Map<?, ?>) ManifestJson.read(modelJson, 2 * emon.Model.maxDepth() + 32);
        Deque<Block> pending = new ArrayDeque<>();
        if (document.get("furniture") instanceof List<?> furniture) {
            for (int i = furniture.size() - 1; i >= 0; i--) {
                pending.push(new Block((Map<?, ?>) furniture.get(i), false));
            }
        }
        pending.push(new Block((Map<?, ?>) document.get("body"), true));
        List<Model.Mark> marks = new ArrayList<>();
        while (!pending.isEmpty()) {
            Block block = pending.pop();
            Map<?, ?> node = block.node();
            Object kind = node.get("kind");
            if (node.get("children") instanceof List<?> children) {
                for (int i = children.size() - 1; i >= 0; i--) {
                    pending.push(new Block((Map<?, ?>) children.get(i), block.body()));
                }
            }
            if (kind instanceof String name && TEXT_KINDS.contains(name)) {
                int id = ((Number) node.get("id")).intValue();
                retain(marks, node, id, block.body());
                if (block.body() && node.get("text") instanceof String text && !text.isEmpty()) {
                    Set<Model.Mark> seen = new HashSet<>();
                    var spans = live != null ? live.getOrDefault(id, List.of())
                        : Model.savedMarkCandidates(id, text, textBreaks(node.get("textBreaks")),
                            geometry(node.get("lines"), 2), geometry(node.get("at"), 0), name.equals("cell"));
                    for (Model.MarkCandidate span : spans) {
                        for (Model.Mark mark : recognizeAll(id, span.start(), span.text())) {
                            if (seen.add(mark)) {
                                marks.add(mark);
                            }
                        }
                    }
                }
            }
        }
        return marks;
    }

    // The JSON's textBreaks as scalar offsets; anything that is not a list of integers is no breaks (the core finder
    // ignores breaks that do not rise strictly inside the text).
    static int[] textBreaks(Object raw) {
        if (!(raw instanceof List<?> list)) {
            return new int[0];
        }
        int[] breaks = new int[list.size()];
        for (int i = 0; i < breaks.length; i++) {
            if (!(list.get(i) instanceof Number number) || number.doubleValue() != Math.rint(number.doubleValue())
                || number.doubleValue() < 0 || number.doubleValue() > Integer.MAX_VALUE) {
                return new int[0];
            }
            breaks[i] = (int) number.doubleValue();
        }
        return breaks;
    }

    private static int[] geometry(Object raw, int pageColumn) {
        if (!(raw instanceof List<?> rows)) return new int[0];
        int width = pageColumn + 5;
        int[] output = new int[rows.size() * width];
        int at = 0;
        for (Object item : rows) {
            if (!(item instanceof List<?> row) || row.size() != width) return new int[0];
            for (int col = 0; col < width; col++) {
                if (!(row.get(col) instanceof Number number)) return new int[0];
                double n = number.doubleValue();
                double value = col <= pageColumn ? n : Math.round(n * 100);
                if (!Double.isFinite(n) || !(value >= Integer.MIN_VALUE && value <= Integer.MAX_VALUE)
                    || value != (int) value) return new int[0];
                output[at++] = (int) value;
            }
        }
        return output;
    }

    private void retain(List<Model.Mark> marks, Map<?, ?> node, int id, boolean refresh) {
        if (!(node.get("marks") instanceof List<?> existing)) {
            return;
        }
        for (Object raw : existing) {
            Map<?, ?> mark = (Map<?, ?>) raw;
            String markSource = (String) mark.get("source");
            if (!refresh || !source.equals(markSource)) {
                marks.add(new Model.Mark(id, ((Number) mark.get("start")).intValue(), ((Number) mark.get("length")).intValue(),
                    (String) mark.get("tag"), markSource, (Double) mark.get("confidence"), (String) mark.get("term")));
            }
        }
    }

    private record Recognition(String tag, Double confidence, String term) {}

    private record Block(Map<?, ?> node, boolean body) {}
}
