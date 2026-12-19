package emon.marks.financial;

import emon.api.LabelScorer;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.HexFormat;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

/** A verified signed int8 projection that embeds text as a unit vector. */
public final class FinancialEmbedding {
    private static final String FORMAT = "emon-label-embedding/1";
    private static final Pattern MODEL_ID = Pattern.compile("[A-Za-z0-9][A-Za-z0-9._:/-]*");
    private static final Pattern SHA256 = Pattern.compile("[0-9a-f]{64}");
    private static FinancialEmbedding bundled;

    private final String modelId;
    private final LabelScorer scorer;

    private FinancialEmbedding(String modelId, LabelScorer scorer) {
        this.modelId = modelId;
        this.scorer = scorer;
    }

    /** Load the manifest and raw signed weight bytes from an artifact directory. */
    public static FinancialEmbedding load(Path directory) throws IOException {
        return load(Files.readString(directory.resolve("manifest.json")), Files.readAllBytes(directory.resolve("weights.i8")));
    }

    /** Verify the projection bundled with the add-on on first use and reuse it across recognizers. */
    public static synchronized FinancialEmbedding loadDefault() throws IOException {
        if (bundled == null) {
            bundled = load(new String(readResource("manifest.json"), StandardCharsets.UTF_8), readResource("weights.i8"));
        }
        return bundled;
    }

    private static byte[] readResource(String name) throws IOException {
        try (var resource = FinancialEmbedding.class.getResourceAsStream("pack/" + name)) {
            if (resource == null) throw new IOException("This build has no bundled financial projection: " + name);
            return resource.readAllBytes();
        }
    }

    /** Verify the manifest and retain a private copy of the row-major signed weights. */
    public static FinancialEmbedding load(String manifestJson, byte[] input) {
        Object parsed = ManifestJson.read(manifestJson);
        if (!(parsed instanceof Map<?, ?> manifest) || !FORMAT.equals(manifest.get("format"))
            || !(manifest.get("model") instanceof String name) || !MODEL_ID.matcher(name).matches()
            || !(manifest.get("weights_sha256") instanceof String checksum) || !SHA256.matcher(checksum).matches()) {
            throw invalidManifest();
        }
        int buckets = size(manifest.get("buckets"), 65_536);
        int dimensions = size(manifest.get("dimensions"), 256);
        if (Integer.bitCount(buckets) != 1) {
            throw invalidManifest();
        }

        double[] scales;
        if (manifest.containsKey("weight_scales")) {
            if (manifest.containsKey("weight_scale")) {
                throw invalidField("scales");
            }
            scales = axes(manifest.get("weight_scales"), dimensions, "scales");
        } else {
            scales = new double[dimensions];
            Arrays.fill(scales, finite(manifest.get("weight_scale"), "scales"));
        }
        double[] bias = manifest.containsKey("bias") ? axes(manifest.get("bias"), dimensions, "bias") : new double[dimensions];
        if (input == null || input.length != buckets * dimensions) {
            throw new IllegalArgumentException("invalid financial embedding weight length");
        }
        byte[] weights = input.clone();
        if (!checksum.equals(sha256(weights))) {
            throw new IllegalArgumentException("financial embedding weight checksum mismatch");
        }
        return new FinancialEmbedding(name, new LabelScorer(buckets, weights, scales, bias));
    }

    /** The model identifier recorded in the manifest. */
    public String modelId() {
        return modelId;
    }

    /** The length of every returned vector. */
    public int dimensions() {
        return scorer.dimensions();
    }

    /** Return a fresh unit vector or null for text without a nonzero projection. */
    public double[] embed(String text) {
        int[] vector = vectors(text, false);
        return vector.length == 0 ? null : Arrays.stream(vector).mapToDouble(q -> q / LabelScorer.Q30).toArray();
    }

    int[] vectors(String text, boolean ocrFold) {
        return scorer.vectors(text, ocrFold);
    }

    private static int size(Object value, int max) {
        if (value instanceof Double number && number >= 1 && number <= max && number == number.intValue()) {
            return number.intValue();
        }
        throw invalidManifest();
    }

    private static double[] axes(Object value, int dimensions, String field) {
        if (!(value instanceof List<?> entries) || entries.size() != dimensions) {
            throw invalidField(field);
        }
        double[] result = new double[dimensions];
        for (int axis = 0; axis < dimensions; axis++) {
            result[axis] = finite(entries.get(axis), field);
        }
        return result;
    }

    private static double finite(Object value, String field) {
        if (value instanceof Double number && Double.isFinite(number)) {
            return number;
        }
        throw invalidField(field);
    }

    private static String sha256(byte[] bytes) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
        } catch (NoSuchAlgorithmException failure) {
            throw new AssertionError(failure);
        }
    }

    private static IllegalArgumentException invalidManifest() {
        return new IllegalArgumentException("invalid financial embedding manifest");
    }

    private static IllegalArgumentException invalidField(String field) {
        return new IllegalArgumentException("invalid financial embedding manifest " + field);
    }
}
