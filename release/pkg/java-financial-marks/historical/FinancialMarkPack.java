package emon.marks.financial;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.regex.Pattern;

/** A verified, immutable financial label model for use outside the core SDK. */
public final class FinancialMarkPack {
    public static final String FINANCIAL_ROLES = "financial_roles";
    public static final String TRANSACTION_DATE = "transaction_date";
    public static final String TRANSACTION_TIME = "transaction_time";

    private static final String PAYABLE = "payable_total";
    private static final String FORMAT = "emon-financial-label-pack/1";
    private static final String RESOURCE_DIRECTORY = "/emon/marks/financial/pack/";
    private static final List<String> HEADS = List.of(FINANCIAL_ROLES, TRANSACTION_DATE, TRANSACTION_TIME);
    private static final Pattern SHA256 = Pattern.compile("[0-9a-f]{64}");
    private static final Pattern IDENTIFIER = Pattern.compile("[A-Za-z0-9][A-Za-z0-9._:/-]*");

    private final String modelId;
    private final Map<String, Head> heads;

    private FinancialMarkPack(String modelId, Map<String, Head> heads) {
        this.modelId = modelId;
        this.heads = Map.copyOf(heads);
    }

    /** Files are read and verified once. All subsequent scoring uses this snapshot. */
    public static FinancialMarkPack load(Path directory) throws IOException {
        return load(Files.readString(directory.resolve("manifest.json")), Files.readAllBytes(directory.resolve("weights.i8")));
    }

    /** Load and verify the pack included as classpath resources in the staged add-on JAR. */
    public static FinancialMarkPack loadDefault() throws IOException {
        return load(new String(resource("manifest.json"), StandardCharsets.UTF_8), resource("weights.i8"));
    }

    private static byte[] resource(String name) throws IOException {
        try (InputStream input = FinancialMarkPack.class.getResourceAsStream(RESOURCE_DIRECTORY + name)) {
            if (input == null) {
                throw new IOException("the add-on has no bundled financial mark resource: " + name);
            }
            return input.readAllBytes();
        }
    }

    /** Load a shared pack from its JSON text and int8 weight file bytes. */
    public static FinancialMarkPack load(String manifestJson, byte[] weights) {
        Object parsed = ManifestJson.read(Objects.requireNonNull(manifestJson));
        Objects.requireNonNull(weights);
        if (!(parsed instanceof Map<?, ?> manifest) || !FORMAT.equals(manifest.get("format"))
            || !(manifest.get("model") instanceof String modelId) || modelId.isEmpty()
            || !(manifest.get("heads") instanceof Map<?, ?> definitions) || !definitions.containsKey(FINANCIAL_ROLES)
            || !HEADS.containsAll(definitions.keySet())) {
            throw new IllegalArgumentException("invalid financial mark pack manifest");
        }

        Map<String, Head> heads = new LinkedHashMap<>();
        int end = 0;
        for (String name : HEADS) {
            if (!definitions.containsKey(name)) {
                continue;
            }
            if (!(definitions.get(name) instanceof Map<?, ?> definition)) {
                throw new IllegalArgumentException("invalid financial mark pack head: " + name);
            }
            int offset = integer(definition.get("offset"));
            int length = integer(definition.get("length"));
            if (offset != end || length < 1 || length > weights.length - end) {
                throw new IllegalArgumentException("invalid financial mark pack head range: " + name);
            }
            end += length;
            heads.put(name, readHead(name, definition.get("model"), Arrays.copyOfRange(weights, offset, end)));
        }
        if (end != weights.length) {
            throw new IllegalArgumentException("unexpected trailing bytes in financial mark pack");
        }
        return new FinancialMarkPack(modelId, heads);
    }

    /** The model version recorded in the shared manifest. */
    public String modelId() {
        return modelId;
    }

    /** The loaded model heads in pack order. */
    public List<String> headNames() {
        return HEADS.stream().filter(heads::containsKey).toList();
    }

    /** Role names in the order returned by {@link #score}. */
    public List<String> roles(String head) {
        return head(head).roles();
    }

    /** Score a label for the selected head, or return null when it has no usable features. */
    public double[] score(String head, String label) {
        return head(head).score(label);
    }

    private Head head(String name) {
        Head head = heads.get(name);
        if (head == null) {
            throw new IllegalArgumentException("financial mark pack has no head: " + name);
        }
        return head;
    }

    /** Prepare a reusable recognizer from raw aliases grouped by the tag to emit. */
    public Recognizer recognizer(Map<String, List<String>> aliases) {
        return new Recognizer(aliases);
    }

    /** Map supported model roles directly to application tags without aliases. */
    public Recognizer recognizerForRoles(Map<String, String> roleTags) {
        if (roleTags == null || roleTags.isEmpty()) {
            throw new IllegalArgumentException("roleTags must map supported financial roles to output tags");
        }
        var recognizer = new Recognizer();
        for (var entry : roleTags.entrySet()) {
            String role = entry.getKey();
            String tag = entry.getValue();
            boolean temporal = TRANSACTION_DATE.equals(role) || TRANSACTION_TIME.equals(role);
            if (!PAYABLE.equals(role) && !(temporal && heads.containsKey(role))) {
                throw new IllegalArgumentException("financial recognizer has no supported head for " + role);
            }
            if (tag == null || !IDENTIFIER.matcher(tag).matches()) {
                throw new IllegalArgumentException("invalid output tag for " + role);
            }
            bind(recognizer.tagsByRole, role, tag);
        }
        return recognizer;
    }

    /** Configured label recognition using the pack's acceptance thresholds. */
    public final class Recognizer {
        private final Map<String, Set<String>> exact = new HashMap<>();
        private final Map<String, Set<String>> tagsByRole = new HashMap<>();

        private Recognizer() {}

        private Recognizer(Map<String, List<String>> aliases) {
            for (var entry : aliases.entrySet()) {
                String tag = entry.getKey();
                List<String> terms = entry.getValue();
                if (tag == null || !IDENTIFIER.matcher(tag).matches() || terms == null || terms.isEmpty()) {
                    throw new IllegalArgumentException("invalid mark definition for " + tag);
                }
                for (String alias : terms) {
                    if (alias == null || alias.codePointCount(0, alias.length()) > LabelFeatures.LABEL_LIMIT) {
                        throw new IllegalArgumentException("invalid mark definition for " + tag);
                    }
                    String normalized = LabelFeatures.normalize(alias);
                    if (normalized.isEmpty()) {
                        throw new IllegalArgumentException("invalid mark definition for " + tag);
                    }
                    bind(exact, normalized, tag);
                    String role = acceptedRole(alias);
                    if (role != null) {
                        bind(tagsByRole, role, tag);
                    }
                }
            }
        }

        /** Return the tag for this printed label or null when recognition abstains. */
        public String recognize(String text) {
            if (text == null || text.codePoints().noneMatch(Character::isLetter)) {
                return null;
            }
            Set<String> tags = exact.isEmpty() ? null : exact.get(LabelFeatures.normalize(text));
            if (tags == null && !tagsByRole.isEmpty()) {
                tags = tagsByRole.get(acceptedRole(text));
            }
            return tags != null && tags.size() == 1 ? tags.iterator().next() : null;
        }
    }

    private static void bind(Map<String, Set<String>> index, String key, String tag) {
        index.computeIfAbsent(key, ignored -> new HashSet<>()).add(tag);
    }

    private String acceptedRole(String text) {
        String accepted = null;
        for (String name : HEADS) {
            Head head = heads.get(name);
            if (head != null && head.accepts(text)) {
                if (accepted != null) {
                    return null;
                }
                accepted = FINANCIAL_ROLES.equals(name) ? PAYABLE : name;
            }
        }
        return accepted;
    }

    private static Head readHead(String name, Object raw, byte[] weights) {
        if (!(raw instanceof Map<?, ?> manifest) || !(manifest.get("roles") instanceof List<?> roles)
            || roles.isEmpty() || roles.size() > 64 || !(manifest.get("bias") instanceof List<?> rawBias)
            || rawBias.size() != roles.size() || !(manifest.get("sha256") instanceof String digest)
            || !SHA256.matcher(digest).matches()) {
            throw new IllegalArgumentException("invalid financial mark model manifest: " + name);
        }
        List<String> names = new ArrayList<>();
        Set<String> known = new HashSet<>();
        double[] bias = new double[roles.size()];
        for (int i = 0; i < roles.size(); i++) {
            if (!(roles.get(i) instanceof String role) || role.isEmpty() || !known.add(role)) {
                throw new IllegalArgumentException("invalid financial mark model roles: " + name);
            }
            names.add(role);
            bias[i] = finite(rawBias.get(i), "bias");
        }
        int buckets = integer(manifest.get("buckets"));
        double scale = finite(manifest.get("weight_scale"), "weight scale");
        if (buckets < 1 || buckets > 65536 || Integer.bitCount(buckets) != 1 || scale <= 0
            || weights.length != buckets * roles.size()) {
            throw new IllegalArgumentException("invalid financial mark model shape: " + name);
        }
        if (!digest.equals(sha256(weights))) {
            throw new IllegalArgumentException("financial mark model checksum mismatch: " + name);
        }

        if (FINANCIAL_ROLES.equals(name)) {
            int payable = names.indexOf(PAYABLE);
            if (payable < 0 || names.size() < 2) {
                throw new IllegalArgumentException("financial mark model needs a payable role and a competing role");
            }
            return new Head(List.copyOf(names), buckets, bias, scale, weights, payable,
                probability(manifest.get("payable_min_probability")), probability(manifest.get("payable_min_margin")));
        }
        if (names.size() != 1 || !name.equals(names.getFirst())) {
            throw new IllegalArgumentException("financial mark model is missing the " + name + " head");
        }
        return new Head(List.copyOf(names), buckets, bias, scale, weights, 0, probability(manifest.get("min_probability")), 0);
    }

    private static int integer(Object value) {
        if (value instanceof Double n && n == n.intValue()) {
            return n.intValue();
        }
        return -1;
    }

    private static double finite(Object value, String field) {
        if (value instanceof Double n && Double.isFinite(n)) {
            return n;
        }
        throw new IllegalArgumentException("invalid financial mark model " + field);
    }

    private static double probability(Object value) {
        double probability = finite(value, "acceptance threshold");
        if (probability < 0 || probability > 1) {
            throw new IllegalArgumentException("invalid financial mark model acceptance threshold");
        }
        return probability;
    }

    private static String sha256(byte[] bytes) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
        } catch (NoSuchAlgorithmException failure) {
            throw new AssertionError(failure);
        }
    }

    private record Head(List<String> roles, int buckets, double[] bias, double scale, byte[] weights,
                        int target, double threshold, double margin) {
        double[] score(String text) {
            long sumSquares = 0;
            long[] sums = new long[roles.size()];
            for (var entry : LabelFeatures.featureCounts(text, buckets).entrySet()) {
                int count = entry.getValue();
                sumSquares += (long) count * count;
                int offset = entry.getKey() * sums.length;
                for (int role = 0; role < sums.length; role++) {
                    sums[role] += (long) count * weights[offset + role];
                }
            }
            if (sumSquares == 0) {
                return null;
            }
            double normalization = scale / Math.sqrt(sumSquares);
            double[] logits = new double[sums.length];
            double max = Double.NEGATIVE_INFINITY;
            for (int role = 0; role < logits.length; role++) {
                logits[role] = sums[role] * normalization + bias[role];
                if (!Double.isFinite(logits[role])) {
                    return null;
                }
                max = Math.max(max, logits[role]);
            }
            if (logits.length == 1) {
                return new double[] {1 / (1 + Math.exp(-logits[0]))};
            }
            double total = 0;
            for (int role = 0; role < logits.length; role++) {
                logits[role] = Math.exp(logits[role] - max);
                total += logits[role];
            }
            for (int role = 0; role < logits.length; role++) {
                logits[role] /= total;
            }
            return logits;
        }

        boolean accepts(String text) {
            double[] scores = score(text);
            if (scores == null || scores[target] < threshold) {
                return false;
            }
            if (scores.length == 1) {
                return true;
            }
            double rival = 0;
            for (int i = 0; i < scores.length; i++) {
                if (i != target) {
                    rival = Math.max(rival, scores[i]);
                }
            }
            return scores[target] > rival && scores[target] - rival >= margin;
        }
    }
}
