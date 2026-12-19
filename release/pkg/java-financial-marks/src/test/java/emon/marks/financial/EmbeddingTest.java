package emon.marks.financial;

import java.util.Arrays;
import java.util.List;

final class EmbeddingTest {
    private static final String MANIFEST = """
        {"format":"emon-label-embedding/1","model":"projection-fixture","buckets":16,"dimensions":4,
         "weight_scale":0.017,"weights_sha256":"d05c9e03509d9dca5373479b0cad2e776e1eda37e12952d6c0d891b6fbfaedf2"}
        """;
    private static final String ZERO_HASH = "f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b";

    private EmbeddingTest() {}

    private static byte[] weights() {
        byte[] weights = new byte[64];
        for (int i = 0; i < weights.length; i++) {
            weights[i] = (byte) (i * 53 + 191);
        }

        return weights;
    }

    static FinancialEmbedding fixture() {
        return FinancialEmbedding.load(MANIFEST, weights());
    }

    static void check() {
        byte[] weights = weights();
        var scalar = FinancialEmbedding.load(MANIFEST, weights);
        if (!scalar.modelId().equals("projection-fixture") || scalar.dimensions() != 4) {
            throw new AssertionError("projection metadata");
        }
        // Kin Q30 vectors from the shared signed-int8 fixture.
        assertVector(scalar, "Total", -0.5515216048806906, -0.09311403706669807, -0.09311403706669807, 0.8237010985612869);
        assertVector(scalar, "TOTAL A PAGAR", -0.7269746121019125, 0.1781190810725093, 0.022782613523304462, 0.6627688501030207);
        assertVector(scalar, "Samlet beløb", -0.0571745028719306, -0.34304701909422874, 0.8347477484494448, -0.42690289951860905);
        assertVector(scalar, "YHTEENSA\u0308", 0.8442814731970429, -0.05524941999465227, -0.07078841514885426, -0.5283233597874641);
        assertVector(scalar, "KAẞENBON", 0.04772793687880039, 0.67879918217659, -0.7265273481607437, -0.09545610193163157);
        assertVector(scalar, "合　計", 0.23663157504051924, 0.38078645057976246, 0.5249413251876831, -0.7234942335635424);
        assertVector(scalar, "𠀀 𠀀", -0.6225290102884173, 0.052423412911593914, 0.7273760121315718, 0.2839606162160635);
        assertVector(scalar, "14:35", -0.2620238810777664, 0.7635446609929204, 0.2715089153498411, -0.5240477630868554);

        var biased = FinancialEmbedding.load(MANIFEST.replace("\"weight_scale\":0.017,",
            "\"weight_scales\":[0.031,0.1,0.05,0.012],\"bias\":[0.075,-0.2,0.99,0],"), weights);
        assertVector(biased, "Total", -0.7493293583393097, -0.4809623630717397, 0.08928501326590776, 0.44632858596742153);
        assertVector(biased, "TOTAL A PAGAR", -0.747845440171659, 0.565009000711143, 0.22186919674277306, 0.2688235342502594);
        assertVector(biased, "Samlet beløb", -0.014147074893116951, -0.5658916458487511, 0.8205427788197994, -0.07922475412487984);
        for (String empty : new String[] {null, "", "🧾", "𠀀".repeat(121)}) {
            if (biased.embed(empty) != null) {
                throw new AssertionError("bias must not embed a label without features");
            }
        }

        for (String invalid : List.of(
            MANIFEST.replace("emon-label-embedding/1", "emon-financial-label-pack/1"),
            MANIFEST.replace("projection-fixture", "bad\\n"), MANIFEST.replace("\"buckets\":16", "\"buckets\":6"),
            MANIFEST.replace("\"dimensions\":4", "\"dimensions\":1.5"), MANIFEST.replace("\"dimensions\":4", "\"dimensions\":257"),
            MANIFEST.replace("\"weight_scale\":0.017", "\"weight_scale\":0"),
            MANIFEST.replace("\"weight_scale\":0.017", "\"weight_scale\":0.017,\"weight_scales\":[1,1,1,1]"),
            MANIFEST.replace("\"weight_scale\":0.017", "\"weight_scales\":[1,1,0,1]"),
            MANIFEST.replace("\"weight_scale\":0.017", "\"weight_scale\":0.017,\"bias\":[0,0,0,null]"))) {
            reject(invalid, weights, "manifest");
        }
        reject(MANIFEST, Arrays.copyOf(weights, weights.length - 1), "length");
        reject(MANIFEST, new byte[64], "checksum");

        double[] before = scalar.embed("Total");
        Arrays.fill(scalar.embed("Total"), 0);
        var rescaled = FinancialEmbedding.load(MANIFEST.replace("0.017", Double.toString(Double.MAX_VALUE)), weights);
        Arrays.fill(weights, (byte) 0);
        if (!Arrays.equals(before, scalar.embed("Ｔｏｔａｌ")) || !Arrays.equals(before, rescaled.embed("Total"))) {
            throw new AssertionError("projection must snapshot input, return fresh vectors, and tolerate a large scale");
        }
        var zero = FinancialEmbedding.load(MANIFEST.replaceFirst("[0-9a-f]{64}", ZERO_HASH), weights);
        if (zero.embed("Total") != null) {
            throw new AssertionError("zero projection must abstain");
        }
    }

    private static void assertVector(FinancialEmbedding embedding, String text, double... expected) {
        double[] actual = embedding.embed(text);
        if (actual == null || actual.length != expected.length) {
            throw new AssertionError("projection shape for " + text);
        }
        double norm = 0;
        for (int i = 0; i < actual.length; i++) {
            if (!(Math.abs(actual[i] - expected[i]) < 1e-12)) {
                throw new AssertionError("projection mismatch for " + text + ": " + Arrays.toString(actual));
            }
            norm = Math.hypot(norm, actual[i]);
        }
        if (!(Math.abs(norm - 1) < 2e-6)) {
            throw new AssertionError("projection norm for " + text);
        }
    }

    private static void reject(String manifest, byte[] weights, String reason) {
        try {
            FinancialEmbedding.load(manifest, weights);
            throw new AssertionError("accepted invalid projection: " + reason);
        } catch (IllegalArgumentException expected) {
            if (!expected.getMessage().contains(reason)) {
                throw new AssertionError("unexpected projection rejection: " + expected);
            }
        }
    }
}
