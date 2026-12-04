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

    private static void HashesAndScores() {
        foreach ((string word, uint expected) in new (string, uint)[] {
            ("", 1188227382), ("Total", 900183289), (new string('a', 64), 186755839),
            (new string('a', 65), 2396155345), (new string('a', 513), 107455126),
        }) {
            Check(Blake2s.Hash32(Encoding.UTF8.GetBytes(word)) == expected, $"BLAKE2s digest for {word.Length} bytes");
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
        var spans = Candidates.In("Fecha: 31/12/2011 Hora:").ToArray();
        Check(spans.SequenceEqual(new[] { new LabelSpan("Fecha", 0, 5), new LabelSpan("Hora", 18, 4) }),
            "structured runs delimit both printed labels");
        Check(Candidates.In("🧾\r\n𠀀 Hora:").Single() == new LabelSpan("𠀀 Hora", 3, 6), "original Unicode scalar coordinates");
        const string split = "🧾 Cashier: USER Time: 12:41";
        Check(Candidates.In(split, new[] { 16 }).Last() == new LabelSpan("Time", 16, 4),
            "layout offsets delimit a label at its original Unicode scalar position");
        Check(Candidates.In(split, new[] { 16, 16 }).SequenceEqual(Candidates.In(split)),
            "invalid layout offsets leave the original candidates intact");
        const string ordinary = "Date: 31/12/2011";
        Check(Candidates.In(ordinary, new[] { 5 }).SequenceEqual(Candidates.In(ordinary)),
            "layout does not duplicate an ordinary Date span");
        const string doc = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"cell","text":"Hora:"},
               {"id":2,"kind":"paragraph","text":"14:35"},
               {"id":3,"kind":"paragraph","text":"27/11/2026 14:35"}
            ]}}
            """;
        IReadOnlyList<Mark> marks = recognizer.Marks(doc);
        Check(marks.Count == 1 && marks[0].NodeId == 1 && marks[0].Length == 4, "only a printed label receives an overlay");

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
        Check(withLayout.Marks(layoutDoc).Select(m => (m.NodeId, m.Start, m.Length, m.Tag)).SequenceEqual(new[] {
            (1, 16, 4, "time"), (2, 0, 4, "date"), (2, 31, 4, "time"), (6, 14, 5, "time"), (7, 14, 4, "time"),
        }), "ordinary and delimiter-anchored layout marks preserve positions in saved Model JSON");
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
        const string equal = "\r\n𠀀𠀀 = Total = 12.34";
        LabelSpan[] ordinary = Candidates.In(equal).ToArray();
        LabelSpan[] enriched = Candidates.In(equal, new[] { 1, 1 }).ToArray();
        Check(enriched.Take(ordinary.Length).SequenceEqual(ordinary)
            && enriched.Skip(ordinary.Length).SequenceEqual(new[] {
                new LabelSpan("𠀀𠀀", 2, 2), new LabelSpan("Total", 7, 5),
            }), "equals fields retain ordinary spans and Unicode scalar offsets");
        foreach (string text in new[] { "Total = 12.34", "Tax=Total= 12.34", "x = y = 12.34", "Tax = 12\nTotal = 14" }) {
            Check(Candidates.In(text, Array.Empty<int>()).SequenceEqual(Candidates.In(text)),
                "unsupported equals fields leave ordinary candidates intact");
        }
        Check(Candidates.In(new string('X', 121) + " = Total = 12.34", Array.Empty<int>()).SequenceEqual(
            new[] { new LabelSpan("Total", 124, 5) }), "oversized equals fields count toward the guard without being emitted");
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
            (1, 6, 5, "total"), (2, 2, 5, "total"), (3, 3, 5, "total"),
        }), "only guarded equals and quantity hints add supplier marks");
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
            (1, 2, 5, "total"), (2, 0, 7, "prefixed"), (3, 0, 7, "prefixed"), (4, 2, 5, "total"), (4, 14, 4, "date"),
        }), "a quantity hint replaces only the matching prefixed span");
    }

    private static void PairedLeadingLabels() {
        const string row = "Dato Tid Butik KS BON NR 10.07.22 18:42:22 94 66 11 SE 50 57 49 11";
        var date = new LabelSpan("Dato", 0, 4);
        var time = new LabelSpan("Tid", 5, 3);
        var ordinary = Candidates.In(row).ToArray();
        Check(Candidates.In(row, new[] {5, 9, 43, 49}).SequenceEqual(ordinary.Append(date).Append(time)),
            "paired columns append only the two leading labels");
        const string unicode = "𠀀to\tTi\u0301d Butik 𝟏𝟎.07.22 8:42 𝟗4";
        Check(Candidates.In(unicode, new[] {4, 9, 16}).TakeLast(2).SequenceEqual(new[] {
            new LabelSpan("𠀀to", 0, 3), new LabelSpan("Ti\u0301d", 4, 4),
        }), "paired columns retain Unicode scalar coordinates");
        foreach (string invalid in new[] { row.Replace("Dato ", "Dato\n"), row.Replace("Tid ", "Tid\u00A0"),
            row.Replace("22 18:", "22\n18:"), row.Replace("18:42:22 94", "18:42:22 XX"),
            row.Replace("Butik", "But1k"), row.Replace("10.07.22", "10.07") }) {
            Check(!Candidates.In(invalid, new[] {5, 9, 43}).Contains(time), "unpaired source must not produce the second label");
        }
        foreach (int[] breaks in new[] { new[] {5, 9}, new[] {5, 9, 9} }) {
            Check(Candidates.In(row, breaks).SequenceEqual(ordinary), "missing or malformed layout evidence preserves ordinary spans");
        }
    }

    private static void SlashReferenceLabels() {
        const string row = "Kuitti nro: 13041 / Ostopäivä 27.03.2023";
        Check(Candidates.In(row).SequenceEqual(new[] {
            new LabelSpan("Kuitti nro", 0, 10), new LabelSpan("Ostopäivä", 20, 9),
        }), "slash reference adds the printed date label and retains the original candidate");
        const string unicode = "🧾 Ref: 𝟙𝟚 \t/\t 𠀀𠀀 Ostoaika ： 16:19";
        Check(Candidates.In(unicode).Contains(new LabelSpan("𠀀𠀀 Ostoaika", 14, 11)),
            "slash reference preserves original Unicode scalar coordinates");
        foreach (string invalid in new[] { row.Replace(" / ", " /"), row.Replace(" / ", " / "),
            row.Replace("13041", "𠀀13041"), row.Replace("13041", "-13041"),
            row.Replace("13041", "12345678901234567"), row.Replace("27.03.2023", "27032023") }) {
            Check(!Candidates.In(invalid).Any(span => span.Text == "Ostopäivä"), "an unqualified slash must not add a label");
        }
    }

    private static void StructuredValueDash() {
        Check(Candidates.In("🧾\nKl. \t–\t 19:53").SequenceEqual(new[] { new LabelSpan("Kl.", 2, 3) })
            && Candidates.In("Datum — 2024-01-16").SequenceEqual(new[] { new LabelSpan("Datum", 0, 5) })
            && Candidates.In("Kort–kl. — 19:53").SequenceEqual(new[] { new LabelSpan("Kort–kl.", 0, 8) }),
            "a spaced dash delimits a label and preserves its original scalar span");
        foreach (string row in new[] { "Kl. — 19.53", "Kl. — : 19:53", "Kl. — 19:53", "Kl.— 19:53", "Kl. —19:53" }) {
            Check(Candidates.In(row).Any(span => span.Text.Contains('—')), "an unqualified dash remains in the label");
        }
    }

    public static void Main(string[] args) {
        if (args.Length == 1 && args[0] == "--invariant") {
            try {
                FinancialMarkPack.Load(PackManifest(false), FixtureWeights);
                throw new InvalidOperationException("Expected missing normalization to be diagnosed.");
            } catch (PlatformNotSupportedException) {
                Console.WriteLine("Unavailable Unicode normalization is diagnosed.");
                return;
            }
        }
        HashesAndScores();
        FinancialEmbeddingTest.Run();
        LabelOnlyMarks();
        RoleMappedMarks();
        SupplierCandidates();
        QuantityOverlap();
        PairedLeadingLabels();
        SlashReferenceLabels();
        StructuredValueDash();
        string root = Environment.GetEnvironmentVariable("EMON_ROOT")
            ?? (args.Length > 0 ? args[0] : Path.GetFullPath("../../.."));
        VerifyLive(root);
        if (Environment.GetEnvironmentVariable("EMON_FINANCIAL_PACK") is string packDirectory) {
            FinancialMarkPack.Load(File.ReadAllBytes(Path.Combine(packDirectory, "manifest.json")), File.ReadAllBytes(Path.Combine(packDirectory, "weights.i8")));
        }
        Console.WriteLine("Financial pack conformance and live Model annotation passed.");
    }
}
