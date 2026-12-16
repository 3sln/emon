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

    private final Function<String, List<String>> recognizeTags;
    private final String source;

    FinancialMarkAdapter(String source, Function<String, List<String>> recognizeTags) {
        if (source == null || !source.matches("[A-Za-z0-9][A-Za-z0-9._:/-]*")) {
            throw new IllegalArgumentException("invalid mark source identifier");
        }
        this.source = source;
        this.recognizeTags = recognizeTags;
    }

    /**
     * Discover printed labels and return a new Model with this source's body marks refreshed.
     * Existing marks from other sources are retained.
     */
    public Model annotate(Model model) {
        return model.withMarks(marks(model.toJson(new Options.Json())));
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
        List<String> tags = recognizeTags.apply(label);
        if (tags.isEmpty()) return List.of();
        int length = label.codePointCount(0, label.length());
        return tags.stream().map(tag -> new Model.Mark(nodeId, start, length, tag, source)).toList();
    }

    // This canonical projection exposes the same block text, sibling order and existing marks as the JS adapter.
    List<Model.Mark> marks(String modelJson) {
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
                    for (Model.MarkCandidate span : Model.markCandidates(id, text, textBreaks(node.get("textBreaks")))) {
                        for (String tag : recognizeTags.apply(span.text())) {
                            Model.Mark mark = new Model.Mark(id, span.start(), span.length(), tag, source);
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

    private void retain(List<Model.Mark> marks, Map<?, ?> node, int id, boolean refresh) {
        if (!(node.get("marks") instanceof List<?> existing)) {
            return;
        }
        for (Object raw : existing) {
            Map<?, ?> mark = (Map<?, ?>) raw;
            String markSource = (String) mark.get("source");
            if (!refresh || !source.equals(markSource)) {
                marks.add(new Model.Mark(id, ((Number) mark.get("start")).intValue(), ((Number) mark.get("length")).intValue(),
                    (String) mark.get("tag"), markSource, (Double) mark.get("confidence")));
            }
        }
    }

    private record Block(Map<?, ?> node, boolean body) {}
}
