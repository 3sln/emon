using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using emon.Api;
using emon.FinancialMarks;

static class FinancialEmbeddingTest {
    private const string Manifest = """
        {"format":"emon-label-embedding/1","model":"projection-fixture","buckets":16,"dimensions":4,
         "weight_scale":0.017,"weights_sha256":"d05c9e03509d9dca5373479b0cad2e776e1eda37e12952d6c0d891b6fbfaedf2"}
        """;
    private const string WeightHash = "d05c9e03509d9dca5373479b0cad2e776e1eda37e12952d6c0d891b6fbfaedf2";
    private const string ZeroHash = "f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b";

    internal static void Run() {
        byte[] weights = FixtureWeights();
        var scalar = Load(Manifest, weights);
        Rules(scalar);
        Check(scalar.ModelId == "projection-fixture" && scalar.Dimensions == 4, "projection metadata");
        // JavaScript and Python reference vectors from the shared signed-int8 fixture.
        AssertVector(scalar, "Total", -0.551521597251425, -0.09311403589959123, -0.09311403589959123, 0.8237010868040763);
        AssertVector(scalar, "TOTAL A PAGAR", -0.7269745582474839, 0.17811912253357157, 0.022782678463596363, 0.6627688280318942);
        AssertVector(scalar, "Samlet beløb", -0.057174499862691304, -0.34304699917614784, 0.834747697995293, -0.42690293230809506);
        AssertVector(scalar, "YHTEENSA\u0308", 0.8442813447092694, -0.055249494950299835, -0.07078841540507166, -0.5283232954622422);
        AssertVector(scalar, "KAẞENBON", 0.04772806710598294, 0.6787991766184239, -0.7265272437244069, -0.09545613421196587);
        AssertVector(scalar, "合　計", 0.2366315616796612, 0.3807864210937077, 0.5249412805077541, -0.7234942000780445);
        AssertVector(scalar, "𠀀 𠀀", -0.6225289909534403, 0.05242349397502655, 0.7273759789034933, 0.2839605923647271);
        AssertVector(scalar, "14:35", -0.26202385848165016, 0.763544637385442, 0.27150888503302206, -0.5240477169633003);

        var biased = Load(Manifest.Replace("\"weight_scale\":0.017,",
            "\"weight_scales\":[0.031,0.1,0.05,0.012],\"bias\":[0.075,-0.2,0.99,0],"), weights);
        AssertVector(biased, "Total", -0.7493290877315237, -0.4809622427823542, 0.08928522897035238, 0.44632878820990474);
        AssertVector(biased, "TOTAL A PAGAR", -0.7478452572206578, 0.5650089313679258, 0.22186998397320346, 0.26882352750228744);
        AssertVector(biased, "Samlet beløb", -0.014147286173468812, -0.5658914469387525, 0.8205425980611912, -0.07922480257142536);
        foreach (string? text in new string?[] {null, "", "🧾", string.Concat(Enumerable.Repeat("𠀀", 121))}) {
            Check(biased.Embed(text) == null, "bias must not embed a label without features");
        }

        foreach (string manifest in new[] {
            Manifest.Replace("emon-label-embedding/1", "emon-financial-label-pack/1"),
            Manifest.Replace("projection-fixture", "bad\\n"), Manifest.Replace("\"buckets\":16", "\"buckets\":6"),
            Manifest.Replace("\"dimensions\":4", "\"dimensions\":1.5"), Manifest.Replace("\"dimensions\":4", "\"dimensions\":257"),
            Manifest.Replace("\"weight_scale\":0.017", "\"weight_scale\":0"),
            Manifest.Replace("\"weight_scale\":0.017", "\"weight_scale\":0.017,\"weight_scales\":[1,1,1,1]"),
            Manifest.Replace("\"weight_scale\":0.017", "\"weight_scales\":[1,1,0,1]"),
            Manifest.Replace("\"weight_scale\":0.017", "\"weight_scale\":0.017,\"bias\":[0,0,0,null]"),
        }) {
            Reject(manifest, weights, "manifest");
        }
        Reject(Manifest, weights[1..], "length");
        Reject(Manifest, new byte[64], "checksum");

        double[] before = scalar.Embed("Total")!;
        Array.Fill(scalar.Embed("Total")!, 0.0);
        var rescaled = Load(Manifest.Replace("0.017", "1.7976931348623157e308"), weights);
        Array.Fill(weights, (byte)0);
        Check(before.SequenceEqual(scalar.Embed("Ｔｏｔａｌ")!) && before.SequenceEqual(rescaled.Embed("Total")!),
            "projection must snapshot input, return fresh vectors, and tolerate a large scale");
        var zero = Load(Manifest.Replace(WeightHash, ZeroHash), weights);
        Check(zero.Embed("Total") == null, "zero projection must abstain");
    }

    private static void Rules(FinancialEmbedding embedding) {
        double[] label = embedding.Embed("Total")!, term = embedding.Embed("TOTAL A PAGAR")!;
        double cutoff = 0;
        for (int i = 0; i < label.Length; i++) cutoff += label[i] * term[i];
        var similar = new FinancialEmbeddingTerm("TOTAL A PAGAR", cutoff);
        var above = new FinancialEmbeddingTerm("TOTAL A PAGAR", Math.BitIncrement(cutoff));
        var terms = new List<FinancialEmbeddingTerm> { new("Tax", 1), similar };
        var mark = new Dictionary<string, FinancialEmbeddingRule> {
            ["app:total"] = new(terms),
            ["review"] = new(new[] { similar }, new[] { above }),
            ["excluded"] = new(new[] { similar }, new[] { similar }),
            ["above"] = new(new[] { above }),
        };
        var recognizer = FinancialEmbeddingRecognizer.Create(embedding, mark);
        terms.Clear();
        mark.Clear();
        Check(recognizer.OutputTags.SequenceEqual(new[] { "app:total", "review", "excluded", "above" })
            && recognizer.MatchLabels("Total").SequenceEqual(new[] { "app:total", "review" })
            && recognizer.MatchLabels("🧾").Count == 0,
            "projection rules must snapshot terms and apply exact independent cutoffs");
        const string document = """
            {"emon":"1.3","body":{"kind":"document","children":[
              {"id":2,"kind":"paragraph","text":"🧾\nTotal: 10.00","marks":[
                {"tag":"stale","source":"projection","start":2,"length":5},
                {"tag":"manual","source":"app","start":2,"length":5}]}
            ]}}
            """;
        Check(recognizer.Marks(document, "projection").SequenceEqual(new Mark[] {
            new(2, 2, 5, "manual", "app"), new(2, 2, 5, "app:total", "projection"), new(2, 2, 5, "review", "projection"),
        }), "all projection tags must mark the printed scalar span and retain other sources");

        foreach (var invalid in new Dictionary<string, FinancialEmbeddingRule>[] {
            new(), new() { ["bad tag"] = new(new[] { similar }) },
            new() { ["tag"] = new(Array.Empty<FinancialEmbeddingTerm>()) },
            new() { ["tag"] = new(new FinancialEmbeddingTerm[] { new("🧾", 0) }) },
            new() { ["tag"] = new(new FinancialEmbeddingTerm[] { new("Total", double.NaN) }) },
        }) {
            try {
                FinancialEmbeddingRecognizer.Create(embedding, invalid);
                throw new InvalidOperationException("accepted invalid projection rule");
            } catch (ArgumentException) {
                // Invalid application configuration is rejected before annotating a Model.
            }
        }
    }

    internal static FinancialEmbedding Fixture() => Load(Manifest, FixtureWeights());

    private static byte[] FixtureWeights() => Enumerable.Range(0, 64).Select(i => unchecked((byte)(i * 53 + 191))).ToArray();

    private static FinancialEmbedding Load(string manifest, byte[] weights) =>
        FinancialEmbedding.Load(Encoding.UTF8.GetBytes(manifest), weights);

    private static void AssertVector(FinancialEmbedding projection, string text, params double[] expected) {
        double[]? actual = projection.Embed(text);
        Check(actual?.Length == expected.Length && actual.Zip(expected).All(pair => Math.Abs(pair.First - pair.Second) < 1e-12),
            "projection mismatch for " + text);
        Check(Math.Abs(actual!.Sum(x => x * x) - 1) < 1e-12, "projection norm for " + text);
    }

    private static void Reject(string manifest, byte[] weights, string reason) {
        try {
            Load(manifest, weights);
        } catch (FormatException error) {
            Check(error.Message.Contains(reason, StringComparison.OrdinalIgnoreCase), "unexpected projection rejection: " + error.Message);
            return;
        }
        throw new InvalidOperationException("accepted invalid projection: " + reason);
    }

    private static void Check(bool success, string message) {
        if (!success) throw new InvalidOperationException(message);
    }
}
