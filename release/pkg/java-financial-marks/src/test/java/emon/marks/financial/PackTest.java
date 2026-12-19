package emon.marks.financial;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

public final class PackTest {
    private static final String MANIFEST = """
        {
          "format":"emon-financial-label-pack/1",
          "model":"fixture-v1",
          "heads":{
            "financial_roles":{
              "offset":0, "length":24,
              "model":{
                "roles":["unknown","payable_total","tax"],
                "buckets":8,
                "bias":[0.2,-0.1,0.3],
                "weight_scale":0.013,
                "sha256":"bb9088087ca29d9835198535aa3e8e6288c0fa0690b901a1736d6837a94a61f3",
                "payable_min_probability":0.5,
                "payable_min_margin":0.2
              }
            }
          }
        }
        """;

    private PackTest() {}

    public static void main(String[] args) throws Exception {
        labelFixture();
        packAndScores();
        EmbeddingTest.check();
        roleMapping();
        if (args.length > 0) {
            Path directory = Path.of(args[0]);
            FinancialMarkPack pack = FinancialMarkPack.load(directory);
            byte[] damaged = Files.readAllBytes(directory.resolve("weights.i8"));
            damaged[damaged.length - 1] ^= 1;
            reject(Files.readString(directory.resolve("manifest.json")), damaged, "checksum");
            if (args.length > 1) {
                compareReference(pack, Path.of(args[1]));
            }
        }
        System.out.println("Financial Java model checks passed");
    }

    private static int[] numbers(String field, int radix) {
        return field.isEmpty() ? new int[0] : Arrays.stream(field.split(" "))
            .mapToInt(value -> Integer.parseInt(value, radix)).toArray();
    }

    private static void labelFixture() throws Exception {
        var scorer = new emon.api.LabelScorer(8, "Ph9ghF8$Q@up9&+J(]~A)8Z=".getBytes(StandardCharsets.US_ASCII),
            new double[] {1, 0.5, 0.75}, new double[] {0, -0.25, 0.125});
        for (String row : Files.readAllLines(Path.of(System.getProperty("emon.labelFixture")))) {
            String[] fields = row.split("\\|", -1);
            if (fields[0].equals("H")) {
                int[] raw = numbers(fields[1], 16);
                byte[] bytes = new byte[raw.length];
                for (int i = 0; i < raw.length; i++) bytes[i] = (byte) raw[i];
                check(Blake2s32.digest(bytes) == Integer.parseInt(fields[2]), "digest in shared fixture");
            } else if (fields[0].equals("L")) {
                int[] codepoints = numbers(fields[1], 16);
                String label = new String(codepoints, 0, codepoints.length);
                check(Arrays.equals(scorer.vectors(label, false), numbers(fields[5], 10)), "Q30 for " + label);
            }
        }
    }

    private static byte[] fixture() {
        byte[] result = new byte[24];
        for (int i = 0; i < result.length; i++) {
            result[i] = (byte) (i * 53 + 191);
        }
        return result;
    }

    private static void packAndScores() {
        byte[] bytes = fixture();
        FinancialMarkPack pack = FinancialMarkPack.load(MANIFEST, bytes);
        check(pack.modelId().equals("fixture-v1") &&
            pack.roles(FinancialMarkPack.FINANCIAL_ROLES).equals(List.of("unknown", "payable_total", "tax")), "loaded metadata");
        Arrays.fill(bytes, (byte) 0);
        reject(MANIFEST, bytes, "checksum");
        reject(MANIFEST, new byte[23], "head range");
        reject(MANIFEST, new byte[25], "checksum");
        reject(MANIFEST, Arrays.copyOf(fixture(), 25), "trailing bytes");
        reject(MANIFEST.replace("\"offset\":0", "\"offset\":1"), fixture(), "head range");
        reject(MANIFEST.replace("\"buckets\":8", "\"buckets\":6"), fixture(), "model shape");
        reject(MANIFEST.replace("\"weight_scale\":0.013", "\"weight_scale\":1e1000"), fixture(), "weight scale");
        reject(MANIFEST.replace("\"unknown\",\"payable_total\"", "\"payable_total\",\"payable_total\""), fixture(), "roles");
        reject(MANIFEST.replace("0.5", "1.5"), fixture(), "threshold");
        reject(MANIFEST.replace("\"model\":\"fixture-v1\"", "\"model\":null,\"model\":\"fixture-v1\""), fixture(), "JSON");

        pinned(pack, "Total", 0.7871840171174231, 0.04806056767678067, 0.16475541520579612);
        pinned(pack, "Samlet beløb", 0.7040926366932252, 0.043491770025995566, 0.2524155932807793);
        pinned(pack, "Att betala", 0.4425808143216439, 0.06829174079183722, 0.48912744488651894);
        pinned(pack, "YHTEENSÄ", 0.12270216261532439, 0.5574385473816027, 0.31985929000307295);
        pinned(pack, "TOTAL A PAGAR", 0.5342328828111885, 0.24306571868146765, 0.2227013985073439);
        pinned(pack, "KAẞENBON", 0.4677629076220764, 0.049046306050258094, 0.48319078632766554);
        pinned(pack, "合　計", 0.2693750630563864, 0.6699986959976102, 0.060626240946003336);
        pinned(pack, "𠀀 𠀀", 0.16944659433793052, 0.056647585271913665, 0.7739058203901559);
        check(pack.score(FinancialMarkPack.FINANCIAL_ROLES, "🧾") == null, "symbol-only candidate");
        check(pack.score(FinancialMarkPack.FINANCIAL_ROLES, "𠀀".repeat(121)) == null, "Unicode-scalar input limit");
        check(LabelFeatures.normalize("YHTEENSA\u0308").equals("yhteensä"), "decomposed input");
        check(LabelFeatures.normalize("1ﬂ ＴＯＴＡＬ").equals("1fl total"), "NFKC inputs");

        var recognizer = pack.recognizer(Map.of("total", List.of("YHTEENSÄ")));
        check("total".equals(recognizer.recognize("合計")), "retains the learned payable match");
        check("total".equals(recognizer.recognize("ＹＨＴＥＥＮＳÄ:")), "explicit alias wins");
        check(recognizer.recognize("Total") == null, "negative score abstains");
        check(recognizer.recognize("14:35") == null, "value-only candidate abstains");
        var ambiguous = pack.recognizer(Map.of("total", List.of("YHTEENSÄ"), "other", List.of("YHTEENSÄ")));
        check(ambiguous.recognize("YHTEENSÄ") == null, "conflicting literal aliases abstain");
        check(ambiguous.recognize("合計") == null, "conflicting role bindings abstain");
    }

    private static void reject(String manifest, byte[] weights, String reason) {
        try {
            FinancialMarkPack.load(manifest, weights);
            throw new AssertionError("accepted invalid pack: " + reason);
        } catch (IllegalArgumentException expected) {
            check(expected.getMessage().contains(reason), "pack rejection reason: " + expected);
        }
    }

    private static void roleMapping() {
        var pack = fixturePack();
        Map<String, String> map = new HashMap<>(Map.of("payable_total", "app:total"));
        var recognizer = pack.recognizerForRoles(map);
        map.put("payable_total", "changed");
        check("app:total".equals(recognizer.recognize("合計")), "role mapping recognizes without an alias and snapshots configuration");
        check(recognizer.recognize("Total") == null, "role mapping uses classifier acceptance without literal matches");
        check(recognizer.recognize("14:35") == null, "role mapping marks labels only");
        for (Map<String, String> invalid : List.of(Map.of("tax", "app:tax"), Map.of("transaction_time", "app:time"),
            Map.of("payable_total", "invalid\n"), Map.<String, String>of())) {
            try {
                pack.recognizerForRoles(invalid);
                throw new AssertionError("accepted invalid role mapping: " + invalid);
            } catch (IllegalArgumentException expected) {
                check(expected.getMessage().contains("role") || expected.getMessage().contains("head")
                    || expected.getMessage().contains("tag"), "role mapping rejection reason: " + expected);
            }
        }
        String time = """
            "heads":{
              "transaction_time":{"offset":24,"length":1,"model":{
                "roles":["transaction_time"],"buckets":1,"bias":[1.0986122886681098],
                "weight_scale":0.1,"min_probability":0.7,
                "sha256":"6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d"}},
            """;
        var withTime = FinancialMarkPack.load(MANIFEST.replace("\"heads\":{", time), Arrays.copyOf(fixture(), 25));
        var shared = withTime.recognizerForRoles(Map.of("payable_total", "app:field", "transaction_time", "app:field"));
        check("app:field".equals(shared.recognize("Hora")), "multiple loaded classes may share one app tag");
        check(shared.recognize("合計") == null, "ambiguous model roles retain their abstention");
    }

    private static void pinned(FinancialMarkPack model, String label, double... values) {
        compare(model.score(FinancialMarkPack.FINANCIAL_ROLES, label), values, label);
    }

    static FinancialMarkPack fixturePack() {
        return FinancialMarkPack.load(MANIFEST, fixture());
    }

    // The external reference fixture is generated with the JavaScript implementation.
    private static void compareReference(FinancialMarkPack pack, Path reference) throws Exception {
        Map<?, ?> json = (Map<?, ?>) ManifestJson.read(Files.readString(reference));
        @SuppressWarnings("unchecked")
        Map<String, List<String>> aliases = (Map<String, List<String>>) json.get("aliases");
        var recognizer = pack.recognizer(aliases);
        int checked = 0;
        for (var entry : ((Map<?, ?>) json.get("cases")).entrySet()) {
            String label = (String) entry.getKey();
            Map<?, ?> row = (Map<?, ?>) entry.getValue();
            for (String head : pack.headNames()) {
                List<?> expected = (List<?>) row.get(head);
                double[] actual = pack.score(head, label);
                if (expected == null) {
                    check(actual == null, label + " " + head + " should have no score");
                } else {
                    double[] scores = expected.stream().mapToDouble(value -> (double) value).toArray();
                    compare(actual, scores, label + " " + head);
                }
                ++checked;
            }
            check(Objects.equals(recognizer.recognize(label), row.get("tag")), "label recognition: " + label);
        }
        System.out.println("Compared " + checked + " reference head vectors");
    }

    private static void compare(double[] actual, double[] expected, String label) {
        check(actual != null && actual.length == expected.length, "score shape: " + label);
        for (int i = 0; i < expected.length; i++) {
            check(Math.abs(actual[i] - expected[i]) < 1e-12, "score mismatch: " + label + " " + Arrays.toString(actual));
        }
    }

    private static void check(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }
}
