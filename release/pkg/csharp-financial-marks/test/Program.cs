using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using emon.Api;
using emon.FinancialMarks;

static class Program {
    private const string WeightsHash = "bb9088087ca29d9835198535aa3e8e6288c0fa0690b901a1736d6837a94a61f3";
    private const string ZeroHash = "6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d";
    private static readonly byte[] FixtureWeights = Enumerable.Range(0, 24).Select(i => unchecked((byte)(i * 53 + 191))).ToArray();
    private static readonly byte[] FixtureHead = JsonSerializer.SerializeToUtf8Bytes(new {
        buckets = 8, roles = new[] { "unknown", "payable_total", "tax" }, bias = new[] { 0.2, -0.1, 0.3 },
        weight_scale = 0.013, sha256 = WeightsHash, payable_min_probability = 0.5, payable_min_margin = 0.2,
    });

    private static void Check(bool ok, string what) {
        if (!ok) throw new InvalidOperationException(what);
    }

    private static void Invalid(Action run, string what) {
        try {
            run();
        } catch (FormatException) {
            return;
        }
        throw new InvalidOperationException(what);
    }

    private static byte[] PackManifest(bool time) {
        using var head = JsonDocument.Parse(FixtureHead);
        var heads = new Dictionary<string, object> {
            ["financial_roles"] = new { offset = 0, length = 24, model = head.RootElement },
        };
        if (time) {
            heads["transaction_time"] = new { offset = 24, length = 1, model = new {
                buckets = 1, roles = new[] { "transaction_time" }, bias = new[] { Math.Log(3) },
                weight_scale = 0.1, sha256 = ZeroHash, min_probability = 0.7,
            }};
        }
        return JsonSerializer.SerializeToUtf8Bytes(new { format = "emon-financial-label-pack/1", model = "fixture-v1", heads });
    }

    private static void HashesAndScores(string root) {
        var scorer = new LabelScorer(8, Encoding.ASCII.GetBytes("Ph9ghF8$Q@up9&+J(]~A)8Z="),
            new[] { 1.0, 0.5, 0.75 }, new[] { 0.0, -0.25, 0.125 });
        string fixture = Environment.GetEnvironmentVariable("EMON_LABEL_FIXTURE") ?? Path.Combine(root, "test", "marks", "label-features.txt");
        static int[] Numbers(string field, int radix) =>
            field.Split(' ', StringSplitOptions.RemoveEmptyEntries).Select(value => Convert.ToInt32(value, radix)).ToArray();
        foreach (string row in File.ReadLines(fixture)) {
            string[] fields = row.Split('|');
            if (fields[0] == "H") {
                byte[] input = Numbers(fields[1], 16).Select(value => (byte)value).ToArray();
                Check(unchecked((int)Blake2s.Hash32(input)) == int.Parse(fields[2]), "digest in shared fixture");
            } else if (fields[0] == "L") {
                string label = string.Concat(Numbers(fields[1], 16).Select(char.ConvertFromUtf32));
                Check(scorer.Vectors(label, false).SequenceEqual(Numbers(fields[5], 10)), $"Q30 for {label}");
            }
        }
        using var head = JsonDocument.Parse(FixtureHead);
        byte[] source = (byte[])FixtureWeights.Clone();
        LabelModel model = LabelModel.Load(head.RootElement, source);
        source[0]++;
        Invalid(() => LabelModel.Load(head.RootElement, source), "corrupt weights must fail");
        foreach ((string word, double[] expected) in new (string, double[])[] {
            ("Total", new[] {0.7871840171174231, 0.04806056767678067, 0.16475541520579612}),
            ("Samlet beløb", new[] {0.7040926366932252, 0.043491770025995566, 0.2524155932807793}),
            ("Att betala", new[] {0.4425808143216439, 0.06829174079183722, 0.48912744488651894}),
            ("YHTEENSÄ", new[] {0.12270216261532439, 0.5574385473816027, 0.31985929000307295}),
            ("TOTAL A PAGAR", new[] {0.5342328828111885, 0.24306571868146765, 0.2227013985073439}),
            ("KAẞENBON", new[] {0.4677629076220764, 0.049046306050258094, 0.48319078632766554}),
            ("合　計", new[] {0.2693750630563864, 0.6699986959976102, 0.060626240946003336}),
            ("𠀀 𠀀", new[] {0.16944659433793052, 0.056647585271913665, 0.7739058203901559}),
        }) {
            double[]? actual = model.Score(word);
            Check(actual?.Length == expected.Length && expected.Zip(actual).All(pair => Math.Abs(pair.First - pair.Second) < 1e-12),
                $"Reference score mismatch for {word}");
        }
        Check(model.Score("🧾") == null && model.Score(new string('a', 121)) == null, "blank and long input abstention");
        Check(Labels.Normalize("ＴＯＴＡＬ") == "total" && Labels.Normalize("İ") == "i\u0307"
            && Labels.Normalize("ςΣσ") == "σσσ" && Labels.Normalize("ᏸꮀ") == "ᏰᎰ", "full case folding and NFKC");
    }

    private static void LabelOnlyMarks() {
        byte[] weights = FixtureWeights.Append((byte)0).ToArray();
        byte[] manifest = PackManifest(true);
        FinancialMarkPack pack = FinancialMarkPack.Load(manifest, weights);
        Invalid(() => FinancialMarkPack.Load(manifest, FixtureWeights), "truncated second head");
        Invalid(() => FinancialMarkPack.Load(manifest, weights.Append((byte)0).ToArray()), "trailing bytes");
        byte[] overlap = Encoding.UTF8.GetBytes(Encoding.UTF8.GetString(manifest).Replace("\"offset\":24", "\"offset\":23"));
        Invalid(() => FinancialMarkPack.Load(overlap, weights), "overlapping heads");
        weights[^1] = 1;
        Invalid(() => FinancialMarkPack.Load(manifest, weights), "corrupt second head");

        FinancialMarkRecognizer recognizer = pack.CreateRecognizer("financial",
            new Dictionary<string, string[]> { ["time"] = new[] { "Transaction time" } });
        Check(recognizer.MatchLabel("Hora") == "time", "a printed label can be recognized without any adjacent value");
        Check(recognizer.MatchLabel("12:41") == null, "a numeric value is not a label");
        // The pass offers each block's core mark candidates (emon.Api.Model.MarkCandidates) with its saved textBreaks.
        const string split = "🧾 Cashier: USER Time: 12:41";
        Check(Model.MarkCandidates(0, split, new[] { 16 }).Last() == new MarkCandidate(0, 16, 4, "Time"),
            "layout offsets delimit a label at its original Unicode scalar position");
        Check(Model.MarkCandidates(0, split, new[] { 16, 16 }).SequenceEqual(Model.MarkCandidates(0, split, Array.Empty<int>())),
            "invalid layout offsets are ignored");
        const string doc = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"cell","text":"Hora:"},
               {"id":2,"kind":"paragraph","text":"14:35"},
               {"id":3,"kind":"paragraph","text":"27/11/2026 14:35"}
            ]}}
            """;
        IReadOnlyList<Mark> marks = recognizer.Marks(doc);
        Check(marks.Count == 1 && marks[0].NodeId == 1 && marks[0].Length == 4, "only a printed label receives an overlay");
        const string deflist = """
            {"emon":"1.5","body":{"kind":"document","children":[
               {"kind":"deflist","children":[{"id":1,"kind":"term","text":"Hora:"},{"id":2,"kind":"definition","text":"14:35"}]}
            ]}}
            """;
        IReadOnlyList<Mark> termMarks = recognizer.Marks(deflist);
        Check(termMarks.Count == 1 && termMarks[0].NodeId == 1 && termMarks[0].Length == 4, "a definition list's term is a printed label (D998)");

        var financial = FinancialMarkPack.Load(PackManifest(false), FixtureWeights)
            .CreateRecognizer("financial", new Dictionary<string, string[]> { ["payable"] = new[] { "YHTEENSÄ" }, ["tax"] = new[] { "Tax" } });
        Check(financial.MatchLabel("合計") == "payable" && financial.MatchLabel("Tax") == "tax"
            && financial.MatchLabel("Unknown") == null, "financial aliases and multilingual inference");

        var withLayout = FinancialMarkPack.Load(PackManifest(false), FixtureWeights)
            .CreateRecognizer("financial", new Dictionary<string, string[]> { ["time"] = new[] { "Time" }, ["date"] = new[] { "Date" } });
        const string layoutDoc = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"cell","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16.0]},
               {"id":2,"kind":"paragraph","text":"Date: 31/12/2011 Cashier: USER Time: 12:41","textBreaks":[2,31]},
               {"id":3,"kind":"paragraph","text":"Cashier: USER Time 12:41","textBreaks":[14]},
               {"id":4,"kind":"paragraph","text":"Cashier: USER Time\n: 12:41","textBreaks":[14]},
               {"id":5,"kind":"paragraph","text":"Cashier: USER Time : 12:41","textBreaks":[14]},
               {"id":6,"kind":"paragraph","text":"Cashier: USER Time．","textBreaks":[14]},
               {"id":7,"kind":"paragraph","text":"Cashier: USER Time \t：","textBreaks":[14]},
               {"id":8,"kind":"heading","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16,16]}
            ]}}
            """;
        // A break inside a word (2) splits it; malformed breaks (8) are ignored, and without them `USER Time` is one run.
        Check(withLayout.Marks(layoutDoc).Select(m => (m.NodeId, m.Start, m.Length, m.Tag)).SequenceEqual(new[] {
            (1, 16, 4, "time"), (2, 31, 4, "time"), (3, 14, 4, "time"), (4, 14, 4, "time"), (5, 14, 4, "time"),
            (6, 14, 4, "time"), (7, 14, 4, "time"),
        }), "layout marks preserve positions in saved Model JSON");
    }

    private static void RoleMappedMarks() {
        var pack = FinancialMarkPack.Load(PackManifest(false), FixtureWeights);
        var roleTags = new Dictionary<string, string> { ["payable_total"] = "app:total" };
        var recognizer = pack.CreateRecognizerForRoles("financial", roleTags);
        roleTags["payable_total"] = "changed";
        Check(recognizer.MatchLabel("合計") == "app:total", "role mapping is independent of aliases and snapshots app configuration");
        Check(recognizer.MatchLabel("Total") == null && recognizer.MatchLabel("14:35") == null,
            "role mapping honors model thresholds and skips numeric values");
        foreach (var invalid in new[] {
            new Dictionary<string, string>(),
            new Dictionary<string, string> { ["tax"] = "app:tax" },
            new Dictionary<string, string> { ["transaction_time"] = "app:time" },
            new Dictionary<string, string> { ["payable_total"] = "invalid\n" },
        }) {
            try {
                pack.CreateRecognizerForRoles("financial", invalid);
                throw new InvalidOperationException("Accepted invalid role mapping.");
            } catch (ArgumentException e) {
                Check(e.ParamName == "roleTags", "role mapping validation names its argument");
            }
        }
        var withTime = FinancialMarkPack.Load(PackManifest(true), FixtureWeights.Append((byte)0).ToArray());
        var shared = withTime.CreateRecognizerForRoles("financial", new Dictionary<string, string> {
            ["payable_total"] = "app:field", ["transaction_time"] = "app:field",
        });
        Check(shared.MatchLabel("Hora") == "app:field" && shared.MatchLabel("合計") == null,
            "multiple roles can share an app tag while ambiguous model matches abstain");

        const string document = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"paragraph","text":"合計：5.00","marks":[
                 {"tag":"stale","source":"financial","start":0,"length":2},
                 {"tag":"review","source":"app","start":0,"length":2}]},
               {"id":2,"kind":"paragraph","text":"Total: 5.00"}
            ]}}
            """;
        Check(recognizer.Marks(document).SequenceEqual(new[] {
            new Mark(1, 0, 2, "review", "app"), new Mark(1, 0, 2, "app:total", "financial"),
        }), "role-based recognition replaces only its own marks");
    }

    private static void VerifyLive(string root) {
        byte[] bytes = File.ReadAllBytes(Path.Combine(root, "test/corpus/synth/pdf/receipt-europe.pdf"));
        Model original = new Engine(Options.Config.Defaults()).Convert(new List<Input> { Input.Bytes(bytes) }, Options.Defaults());
        var producer = FinancialMarkPack.Load(PackManifest(false), FixtureWeights)
            .CreateRecognizer("financial", new Dictionary<string, string[]> { ["tax"] = new[] { "Tax" } });
        Node cell = original.Find(Model.Kind.Named("cell")).Single(n => n.Text() == "Tax");
        Model prepared = original.WithMarks(new[] { new Mark(cell.Id(), 0, 3, "other-tag", "other") });
        string json = prepared.ToJson(new Options.Json());
        string html = prepared.ToHtml(new Options.Html());
        Model annotated = producer.Annotate(prepared);
        string markedJson = annotated.ToJson(new Options.Json());
        string markedHtml = annotated.ToHtml(new Options.Html());
        Check(!ReferenceEquals(prepared, annotated) && prepared.ToJson(new Options.Json()) == json &&
            prepared.ToHtml(new Options.Html()) == html, "live annotation preserves its source Model");
        Check(markedJson.Contains("\"tag\":\"other-tag\"") &&
            markedJson.Contains("\"tag\":\"tax\",\"source\":\"financial\",\"start\":0,\"length\":3"), "live Model JSON");
        Check(markedHtml.Contains("data-emon-marks=") && markedHtml.Contains("&quot;tag&quot;:&quot;tax&quot;"), "live Model HTML");
        var embedding = FinancialEmbeddingRecognizer.Create(FinancialEmbeddingTest.Fixture(),
            new Dictionary<string, FinancialEmbeddingRule> { ["projected"] = new(new[] { new FinancialEmbeddingTerm("Tax", -1) }) });
        Model projected = embedding.Annotate(prepared, "projection");
        Check(projected.ToJson(new Options.Json()).Contains("\"tag\":\"projected\",\"source\":\"projection\"")
            && projected.ToHtml(new Options.Html()).Contains("&quot;tag&quot;:&quot;projected&quot;"),
            "a projection-backed pass renders through the native SDK");
    }

    private static void SupplierCandidates() {
        var recognizer = FinancialMarkPack.Load(PackManifest(false), FixtureWeights)
            .CreateRecognizer("financial", new Dictionary<string, string[]> { ["total"] = new[] { "Total" } });
        const string model = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"heading","text":"Tax = Total = 12.34"},
               {"id":2,"kind":"cell","text":"𝟐 Total 12.34","textBreaks":[2]},
               {"id":3,"kind":"cell","text":"22 Total 12.34","textBreaks":[3]},
               {"id":4,"kind":"paragraph","text":"2 Total 12.34","textBreaks":[2]},
               {"id":5,"kind":"cell","text":"123 Total 12.34","textBreaks":[4]},
               {"id":6,"kind":"cell","text":"2 Total 12.34","textBreaks":[2,2]},
               {"id":7,"kind":"cell","text":"2 Total 12.34","textBreaks":[3]},
               {"id":8,"kind":"cell","text":"2 Total 12.34\nOther","textBreaks":[2]}
            ]}}
            """;
        Check(recognizer.Marks(model).Select(m => (m.NodeId, m.Start, m.Length, m.Tag)).SequenceEqual(new[] {
            (1, 6, 5, "total"), (2, 2, 5, "total"), (3, 3, 5, "total"), (4, 2, 5, "total"), (5, 4, 5, "total"),
            (6, 2, 5, "total"), (8, 2, 5, "total"),
        }), "a leading quantity is a value and never part of a label; a break inside the word (7) splits it");
    }

    private static void QuantityOverlap() {
        var recognizer = FinancialMarkPack.Load(PackManifest(false), FixtureWeights)
            .CreateRecognizer("financial", new Dictionary<string, string[]> {
                ["prefixed"] = new[] { "2 Total" }, ["total"] = new[] { "Total" }, ["date"] = new[] { "Date" },
            });
        const string model = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"cell","text":"2 Total 12.34","textBreaks":[2]},
               {"id":2,"kind":"cell","text":"2 Total 12.34"},
               {"id":3,"kind":"cell","text":"2 Total 12.34","textBreaks":[2,2]},
               {"id":4,"kind":"cell","text":"2 Total 12:41 Date:","textBreaks":[2]}
            ]}}
            """;
        Check(recognizer.Marks(model).Select(m => (m.NodeId, m.Start, m.Length, m.Tag)).SequenceEqual(new[] {
            (1, 2, 5, "total"), (2, 2, 5, "total"), (3, 2, 5, "total"), (4, 2, 5, "total"), (4, 14, 4, "date"),
        }), "a leading quantity is never part of a label span");
    }

    public static void Main(string[] args) {
        if (args.Length == 1 && args[0] == "--invariant") {
            FinancialEmbeddingTest.Run();
            return;
        }
        string root = Environment.GetEnvironmentVariable("EMON_ROOT")
            ?? (args.Length > 0 ? args[0] : Path.GetFullPath("../../.."));
        HashesAndScores(root);
        FinancialEmbeddingTest.Run();
        LabelOnlyMarks();
        RoleMappedMarks();
        SupplierCandidates();
        QuantityOverlap();
        VerifyLive(root);
        if (Environment.GetEnvironmentVariable("EMON_FINANCIAL_PACK") is string packDirectory) {
            FinancialMarkPack.Load(File.ReadAllBytes(Path.Combine(packDirectory, "manifest.json")), File.ReadAllBytes(Path.Combine(packDirectory, "weights.i8")));
        }
        Console.WriteLine("Financial pack conformance and live Model annotation passed.");
    }
}
