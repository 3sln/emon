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
        // JavaScript and Python reference vectors from the shared signed-int8 fixture.
        assertVector(scalar, "Total", -0.551521597251425, -0.09311403589959123, -0.09311403589959123, 0.8237010868040763);
        assertVector(scalar, "TOTAL A PAGAR", -0.7269745582474839, 0.17811912253357157, 0.022782678463596363, 0.6627688280318942);
        assertVector(scalar, "Samlet beløb", -0.057174499862691304, -0.34304699917614784, 0.834747697995293, -0.42690293230809506);
        assertVector(scalar, "YHTEENSA\u0308", 0.8442813447092694, -0.055249494950299835, -0.07078841540507166, -0.5283232954622422);
        assertVector(scalar, "KAẞENBON", 0.04772806710598294, 0.6787991766184239, -0.7265272437244069, -0.09545613421196587);
        assertVector(scalar, "合　計", 0.2366315616796612, 0.3807864210937077, 0.5249412805077541, -0.7234942000780445);
        assertVector(scalar, "𠀀 𠀀", -0.6225289909534403, 0.05242349397502655, 0.7273759789034933, 0.2839605923647271);
        assertVector(scalar, "14:35", -0.26202385848165016, 0.763544637385442, 0.27150888503302206, -0.5240477169633003);

        var biased = FinancialEmbedding.load(MANIFEST.replace("\"weight_scale\":0.017,",
            "\"weight_scales\":[0.031,0.1,0.05,0.012],\"bias\":[0.075,-0.2,0.99,0],"), weights);
        assertVector(biased, "Total", -0.7493290877315237, -0.4809622427823542, 0.08928522897035238, 0.44632878820990474);
        assertVector(biased, "TOTAL A PAGAR", -0.7478452572206578, 0.5650089313679258, 0.22186998397320346, 0.26882352750228744);
        assertVector(biased, "Samlet beløb", -0.014147286173468812, -0.5658914469387525, 0.8205425980611912, -0.07922480257142536);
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
        if (!(Math.abs(norm - 1) < 1e-12)) {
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
