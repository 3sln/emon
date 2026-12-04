package emon.marks.financial;

import emon.api.Engine;
import emon.api.Input;
import emon.api.Model;
import emon.api.Node;
import emon.api.Options;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

public final class AdapterTest {
    private AdapterTest() {}

    public static void main(String[] args) throws Exception {
        labels();
        marksInRows();
        layoutBreaks();
        supplierCandidates();
        quantityOverlap();
        pairedLeadingLabels();
        slashReferenceLabels();
        structuredValueDash();
        roleMappedReplacement();
        embeddingRules();
        liveInvoice(Path.of(args[0]));
        System.out.println("Java SDK financial marks adapter passed");
    }

    private static void embeddingRules() {
        var embedding = EmbeddingTest.fixture();
        double[] label = embedding.embed("Total"), term = embedding.embed("TOTAL A PAGAR");
        double cutoff = 0;
        for (int i = 0; i < label.length; i++) cutoff += label[i] * term[i];
        var similar = new FinancialEmbeddingRecognizer.Term("TOTAL A PAGAR", cutoff);
        var terms = new ArrayList<>(List.of(new FinancialEmbeddingRecognizer.Term("Tax", 1), similar));
        var mark = new LinkedHashMap<String, FinancialEmbeddingRecognizer.Rule>();
        mark.put("app:total", new FinancialEmbeddingRecognizer.Rule(terms));
        mark.put("review", new FinancialEmbeddingRecognizer.Rule(List.of(similar),
            List.of(new FinancialEmbeddingRecognizer.Term("TOTAL A PAGAR", Math.nextUp(cutoff)))));
        mark.put("excluded", new FinancialEmbeddingRecognizer.Rule(List.of(similar), List.of(similar)));
        mark.put("above", new FinancialEmbeddingRecognizer.Rule(List.of(new FinancialEmbeddingRecognizer.Term("TOTAL A PAGAR", Math.nextUp(cutoff)))));
        var recognizer = FinancialEmbeddingRecognizer.create(embedding, mark);
        terms.clear();
        mark.clear();
        if (!recognizer.outputTags().equals(List.of("app:total", "review", "excluded", "above"))
            || !recognizer.recognize("Total").equals(List.of("app:total", "review"))
            || !recognizer.recognize("🧾").isEmpty()) {
            throw new AssertionError("Embedding rules must snapshot terms and apply exact independent cutoffs");
        }
        String document = """
            {"emon":"1.3","body":{"kind":"document","children":[
              {"id":2,"kind":"paragraph","text":"🧾\\nTotal: 10.00","marks":[
                {"tag":"stale","source":"projection","start":2,"length":5},
                {"tag":"manual","source":"app","start":2,"length":5}]}
            ]}}
            """;
        var adapter = recognizer.adapter("projection");
        var expected = List.of(new Model.Mark(2, 2, 5, "manual", "app"),
            new Model.Mark(2, 2, 5, "app:total", "projection"), new Model.Mark(2, 2, 5, "review", "projection"));
        if (!adapter.marks(document).equals(expected) || !adapter.recognizeAll(2, 2, "Total").equals(expected.subList(1, 3))) {
            throw new AssertionError("All tags must mark the printed scalar span and retain other sources");
        }
        for (var invalid : List.<Map<String, FinancialEmbeddingRecognizer.Rule>>of(
            Map.of(), Map.of("bad tag", new FinancialEmbeddingRecognizer.Rule(List.of(similar))),
            Map.of("tag", new FinancialEmbeddingRecognizer.Rule(List.of())),
            Map.of("tag", new FinancialEmbeddingRecognizer.Rule(List.of(new FinancialEmbeddingRecognizer.Term("🧾", 0)))),
            Map.of("tag", new FinancialEmbeddingRecognizer.Rule(List.of(new FinancialEmbeddingRecognizer.Term("Total", Double.NaN)))))) {
            try {
                FinancialEmbeddingRecognizer.create(embedding, invalid);
                throw new AssertionError("Accepted invalid embedding rule");
            } catch (IllegalArgumentException expectedError) {
                // Invalid application configuration is rejected before annotating a Model.
            }
        }
    }

    private static FinancialMarkAdapter classifierAdapter(FinancialMarkPack.Recognizer classifier, String source) {
        return new FinancialMarkAdapter(source, text -> {
            String tag = classifier.recognize(text);
            return tag == null ? List.of() : List.of(tag);
        });
    }

    private static void roleMappedReplacement() {
        var adapter = classifierAdapter(
            PackTest.fixturePack().recognizerForRoles(Map.of("payable_total", "app:total")), "financial");
        String document = """
            {"emon":"1.3","body":{"kind":"document","children":[
              {"id":1,"kind":"paragraph","text":"合計：5.00","marks":[
                {"tag":"stale","source":"financial","start":0,"length":2},
                {"tag":"review","source":"app","start":0,"length":2}]},
              {"id":2,"kind":"paragraph","text":"Total: 5.00"}
            ]}}
            """;
        var expected = List.of(new Model.Mark(1, 0, 2, "review", "app"),
            new Model.Mark(1, 0, 2, "app:total", "financial"));
        if (!adapter.marks(document).equals(expected)) {
            throw new AssertionError("Role-based recognition must replace only its own marks");
        }
    }

    private static void liveInvoice(Path path) throws Exception {
        var invoice = Input.bytes(Files.readAllBytes(path));
        Model original = new Engine(Options.Config.defaults()).convert(List.of(invoice), Options.defaults());
        var embeddingRule = new FinancialEmbeddingRecognizer.Rule(List.of(new FinancialEmbeddingRecognizer.Term("Invoice", -1)));
        var projection = FinancialEmbeddingRecognizer.create(EmbeddingTest.fixture(), Map.of("projected", embeddingRule))
            .adapter("projection").annotate(original);
        if (!projection.toJson(new Options.Json()).contains("\"tag\":\"projected\",\"source\":\"projection\"")
            || !projection.toHtml(new Options.Html()).contains("&quot;tag&quot;:&quot;projected&quot;")) {
            throw new AssertionError("A projection-backed pass must render through the native SDK");
        }
        String alias = "invoice";
        Node block = original.find(Model.Kind.named("heading")).stream().filter(
            node -> node.text().toLowerCase(Locale.ROOT).contains(alias)).findFirst().orElseThrow();
        FinancialMarkAdapter adapter = classifierAdapter(
            PackTest.fixturePack().recognizer(Map.of("invoice", List.of(alias))), "finance/java");
        String text = block.text();
        int offset = text.toLowerCase(Locale.ROOT).indexOf(alias);
        Model.Mark mark = adapter.recognize(block.id(), text.codePointCount(0, offset),
            text.substring(offset, offset + alias.length()));
        if (mark == null) {
            throw new AssertionError("The explicit SDK adapter alias did not match");
        }
        Model.Mark review = new Model.Mark(block.id(), mark.start(), mark.length(), "review", "external/review", 0.8);
        Model.Mark stale = new Model.Mark(block.id(), mark.start(), mark.length(), "stale", "finance/java");
        Model previous = original.withMarks(List.of(review, stale));
        Model marked = adapter.annotate(previous);
        Options.Json json = new Options.Json();
        String output = marked.toJson(json);
        if (!output.contains("\"tag\":\"invoice\",\"source\":\"finance/java\"")
            || !output.contains("\"tag\":\"review\",\"source\":\"external/review\"")
            || output.contains("\"tag\":\"stale\"")
            || !previous.toJson(json).contains("\"tag\":\"stale\"")
            || !marked.toHtml(new Options.Html()).contains("data-emon-marks=")
            || original.toJson(json).contains("\"marks\":")
            || !output.equals(adapter.annotate(marked).toJson(json))) {
            throw new AssertionError("The Java SDK did not retain independent, refreshed marks");
        }
    }

    private static void labels() {
        expectLabels("😀\r\n  Date: 12/05/2026 Time: 08:30\n  Grand total £12.34", List.of(
            new CandidateSpans.Span("Date", 5, 4),
            new CandidateSpans.Span("Time", 22, 4),
            new CandidateSpans.Span("Grand total", 36, 11)));
        expectLabels("Invoice: CR 1234/5678 —Date: 27/11/2026", List.of(new CandidateSpans.Span("Date", 23, 4)));
        expectLabels("Clerk: USER Hora: 14:35", List.of(new CandidateSpans.Span("Clerk", 0, 5)));
        expectLabels("14:35", List.of());
        expectLabels("31/12/2011", List.of());
        expectLabels("𠀀12/12/12 Hora: 12:41", List.of(new CandidateSpans.Span("Hora", 10, 4)));
        expectLabels("Fecha: 31/12/2011 Hora:", List.of(new CandidateSpans.Span("Fecha", 0, 5),
            new CandidateSpans.Span("Hora", 18, 4)));
        String longRun = "Date: " + "12/".repeat(10000) + "34 Hora: 12:41";
        expectLabels(longRun, List.of(new CandidateSpans.Span("Date", 0, 4), new CandidateSpans.Span("Hora", 30009, 4)));
    }

    private static void expectLabels(String text, List<CandidateSpans.Span> expected) {
        List<CandidateSpans.Span> actual = CandidateSpans.labels(text);
        if (!actual.equals(expected)) {
            throw new AssertionError("Unexpected label spans for " + text + ": " + actual);
        }
    }

    private static void marksInRows() {
        var adapter = classifierAdapter(PackTest.fixturePack().recognizer(Map.of("time", List.of("Hora"))), "finance/java");
        String document = """
            {"emon":"1.3", "body":{"kind":"document","children":[
              {"kind":"row","children":[{"id":1,"kind":"cell","text":"Fecha: 31/12/2011 Hora:"},{"id":2,"kind":"cell","text":"12:41"}]},
              {"kind":"row","children":[{"id":3,"kind":"cell","text":"Fecha: 31/12/2011 Hora:"},{"id":4,"kind":"cell","text":"12:41 Turno"}]},
              {"kind":"row","children":[{"id":5,"kind":"cell","text":"Fecha: 31/12/2011 Hora:"}]},
              {"kind":"row","children":[{"id":6,"kind":"cell","text":"12:41"}]}
            ]}, "furniture":[{"id":7,"children":[{"id":8,"kind":"paragraph","text":"Time",
              "marks":[{"tag":"manual","source":"finance/java","start":0,"length":4}]}]}]}
            """;
        List<Model.Mark> a = adapter.marks(document);
        List<Model.Mark> expected = List.of(
            new Model.Mark(1, 18, 4, "time", "finance/java"),
            new Model.Mark(3, 18, 4, "time", "finance/java"),
            new Model.Mark(5, 18, 4, "time", "finance/java"),
            new Model.Mark(8, 0, 4, "manual", "finance/java"));
        if (!expected.equals(a)) {
            throw new AssertionError("Unexpected marks on printed labels: " + a);
        }
    }

    private static void layoutBreaks() {
        String ordinary = "Date: 31/12/2011";
        if (!CandidateSpans.labels(ordinary, List.of(5)).equals(CandidateSpans.labels(ordinary))) {
            throw new AssertionError("Layout duplicated the ordinary Date span");
        }
        var adapter = classifierAdapter(
            PackTest.fixturePack().recognizer(Map.of("time", List.of("Time"), "date", List.of("Date"))), "finance/java");
        String document = """
            {"emon":"1.3", "body":{"kind":"document","children":[
              {"id":1,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16]},
              {"id":2,"kind":"heading","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[2,16]},
              {"kind":"row","children":[{"id":3,"kind":"cell","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16.0]}]},
              {"id":4,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16,16]},
              {"id":5,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16,27]},
              {"id":6,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16,2]},
              {"id":7,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16,20.5]},
              {"id":8,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[16,"20"]},
              {"id":9,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":[0,16]},
              {"id":10,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41","textBreaks":"16"},
              {"id":11,"kind":"paragraph","text":"🧾 Cashier: USER Time: 12:41"},
              {"id":12,"kind":"paragraph","text":"Date: 31/12/2011 Cashier: USER Time: 12:41","textBreaks":[2,31]},
              {"id":13,"kind":"paragraph","text":"Cashier: USER Time 12:41","textBreaks":[14]},
              {"id":14,"kind":"paragraph","text":"Cashier: USER Time\\n: 12:41","textBreaks":[14]},
              {"id":15,"kind":"paragraph","text":"Cashier: USER Time : 12:41","textBreaks":[14]},
              {"id":16,"kind":"paragraph","text":"Cashier: USER Time．","textBreaks":[14]},
              {"id":17,"kind":"paragraph","text":"Cashier: USER Time \\t：","textBreaks":[14]}
            ]}}
            """;
        List<Model.Mark> marks = adapter.marks(document);
        List<Model.Mark> expected = List.of(new Model.Mark(1, 16, 4, "time", "finance/java"),
            new Model.Mark(2, 16, 4, "time", "finance/java"), new Model.Mark(3, 16, 4, "time", "finance/java"),
            new Model.Mark(12, 0, 4, "date", "finance/java"), new Model.Mark(12, 31, 4, "time", "finance/java"),
            new Model.Mark(16, 14, 5, "time", "finance/java"), new Model.Mark(17, 14, 4, "time", "finance/java"));
        if (!expected.equals(marks)) {
            throw new AssertionError("Unexpected scalar spans from saved Model text breaks: " + marks);
        }
    }

    private static void supplierCandidates() {
        String equal = "\r\n𠀀𠀀 = Total = 12.34";
        List<CandidateSpans.Span> ordinary = CandidateSpans.labels(equal);
        List<CandidateSpans.Span> enriched = CandidateSpans.labels(equal, List.of(1, 1));
        if (!enriched.subList(0, ordinary.size()).equals(ordinary)
            || !enriched.subList(ordinary.size(), enriched.size()).equals(List.of(
                new CandidateSpans.Span("𠀀𠀀", 2, 2), new CandidateSpans.Span("Total", 7, 5)))) {
            throw new AssertionError("Equals candidates lost their original scalar offsets: " + enriched);
        }
        for (String text : List.of("Total = 12.34", "Tax=Total= 12.34", "x = y = 12.34", "Tax = 12\nTotal = 14")) {
            if (!CandidateSpans.labels(text, List.of()).equals(CandidateSpans.labels(text))) {
                throw new AssertionError("An unsupported equals shape added candidates: " + text);
            }
        }
        if (!CandidateSpans.labels("X".repeat(121) + " = Total = 12.34", List.of()).equals(
            List.of(new CandidateSpans.Span("Total", 124, 5)))) {
            throw new AssertionError("Equals fields exceeded the scalar candidate limit");
        }
        var adapter = classifierAdapter(
            PackTest.fixturePack().recognizer(Map.of("total", List.of("Total"))), "finance/java");
        String model = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"heading","text":"Tax = Total = 12.34"},
               {"id":2,"kind":"cell","text":"𝟐 Total 12.34","textBreaks":[2]},
               {"id":3,"kind":"cell","text":"22 Total 12.34","textBreaks":[3]},
               {"id":4,"kind":"paragraph","text":"2 Total 12.34","textBreaks":[2]},
               {"id":5,"kind":"cell","text":"123 Total 12.34","textBreaks":[4]},
               {"id":6,"kind":"cell","text":"2 Total 12.34","textBreaks":[2,2]},
               {"id":7,"kind":"cell","text":"2 Total 12.34","textBreaks":[3]},
               {"id":8,"kind":"cell","text":"2 Total 12.34\\nOther","textBreaks":[2]}
            ]}}
            """;
        List<Model.Mark> marks = adapter.marks(model);
        List<Model.Mark> expected = List.of(new Model.Mark(1, 6, 5, "total", "finance/java"),
            new Model.Mark(2, 2, 5, "total", "finance/java"), new Model.Mark(3, 3, 5, "total", "finance/java"));
        if (!marks.equals(expected)) {
            throw new AssertionError("Unexpected saved-Model supplier marks: " + marks);
        }
    }

    private static void pairedLeadingLabels() {
        String row = "Dato Tid Butik KS BON NR 10.07.22 18:42:22 94 66 11 SE 50 57 49 11";
        var date = new CandidateSpans.Span("Dato", 0, 4);
        var time = new CandidateSpans.Span("Tid", 5, 3);
        var expected = new ArrayList<>(CandidateSpans.labels(row));
        expected.add(date);
        expected.add(time);
        if (!CandidateSpans.labels(row, List.of(5, 9, 43, 49)).equals(expected)) {
            throw new AssertionError("Paired columns must append only the two leading labels");
        }
        String unicode = "𠀀to\tTi\u0301d Butik 𝟏𝟎.07.22 8:42 𝟗4";
        var spans = CandidateSpans.labels(unicode, List.of(4, 9, 16));
        if (!spans.subList(spans.size() - 2, spans.size()).equals(List.of(
            new CandidateSpans.Span("𠀀to", 0, 3), new CandidateSpans.Span("Ti\u0301d", 4, 4)))) {
            throw new AssertionError("Paired columns must retain Unicode scalar coordinates");
        }
        for (String invalid : List.of(row.replace("Dato ", "Dato\n"), row.replace("Tid ", "Tid "),
            row.replace("22 18:", "22\n18:"), row.replace("18:42:22 94", "18:42:22 XX"),
            row.replace("Butik", "But1k"), row.replace("10.07.22", "10.07"))) {
            var candidates = CandidateSpans.labels(invalid, List.of(5, 9, 43));
            if (candidates.contains(time)) {
                throw new AssertionError("Unpaired source must not produce the second label: " + invalid);
            }
        }
        for (var breaks : List.of(List.of(5, 9), List.of(5, 9, 9))) {
            if (!CandidateSpans.labels(row, breaks).equals(CandidateSpans.labels(row))) {
                throw new AssertionError("Missing or malformed layout evidence must preserve ordinary spans");
            }
        }
    }

    private static void slashReferenceLabels() {
        String row = "Kuitti nro: 13041 / Ostopäivä 27.03.2023";
        if (!CandidateSpans.labels(row).equals(List.of(new CandidateSpans.Span("Kuitti nro", 0, 10),
            new CandidateSpans.Span("Ostopäivä", 20, 9)))) {
            throw new AssertionError("Slash reference should add the printed date label and retain the original candidate");
        }
        String unicode = "🧾 Ref: 𝟙𝟚 \t/\t 𠀀𠀀 Ostoaika ： 16:19";
        if (!CandidateSpans.labels(unicode).contains(new CandidateSpans.Span("𠀀𠀀 Ostoaika", 14, 11))) {
            throw new AssertionError("Slash reference must preserve original Unicode scalar coordinates");
        }
        for (String invalid : List.of(row.replace(" / ", " /"), row.replace(" / ", " / "),
            row.replace("13041", "𠀀13041"), row.replace("13041", "-13041"),
            row.replace("13041", "12345678901234567"), row.replace("27.03.2023", "27032023"))) {
            if (CandidateSpans.labels(invalid).stream().anyMatch(span -> span.text().equals("Ostopäivä"))) {
                throw new AssertionError("An unqualified slash must not add a label: " + invalid);
            }
        }
    }

    private static void structuredValueDash() {
        if (!CandidateSpans.labels("🧾\nKl. \t–\t 19:53").equals(List.of(new CandidateSpans.Span("Kl.", 2, 3)))
            || !CandidateSpans.labels("Datum — 2024-01-16").equals(List.of(new CandidateSpans.Span("Datum", 0, 5)))
            || !CandidateSpans.labels("Kort–kl. — 19:53").equals(List.of(new CandidateSpans.Span("Kort–kl.", 0, 8)))) {
            throw new AssertionError("A spaced dash delimits a label and preserves its original scalar span");
        }
        for (String row : List.of("Kl. — 19.53", "Kl. — : 19:53", "Kl. — 19:53", "Kl.— 19:53", "Kl. —19:53")) {
            if (CandidateSpans.labels(row).stream().noneMatch(span -> span.text().contains("—"))) {
                throw new AssertionError("An unqualified dash must remain in the label: " + row);
            }
        }
    }

    private static void quantityOverlap() {
        var recognizer = PackTest.fixturePack().recognizer(Map.of(
            "prefixed", List.of("2 Total"), "total", List.of("Total"), "date", List.of("Date")));
        var adapter = classifierAdapter(recognizer, "finance/java");
        String model = """
            {"emon":"1.3","body":{"kind":"document","children":[
               {"id":1,"kind":"cell","text":"2 Total 12.34","textBreaks":[2]},
               {"id":2,"kind":"cell","text":"2 Total 12.34"},
               {"id":3,"kind":"cell","text":"2 Total 12.34","textBreaks":[2,2]},
               {"id":4,"kind":"cell","text":"2 Total 12:41 Date:","textBreaks":[2]}
            ]}}
            """;
        List<Model.Mark> marks = adapter.marks(model);
        if (!marks.equals(List.of(new Model.Mark(1, 2, 5, "total", "finance/java"),
            new Model.Mark(2, 0, 7, "prefixed", "finance/java"),
            new Model.Mark(3, 0, 7, "prefixed", "finance/java"),
            new Model.Mark(4, 2, 5, "total", "finance/java"), new Model.Mark(4, 14, 4, "date", "finance/java")))) {
            throw new AssertionError("A quantity hint changed unrelated or unhinted candidates: " + marks);
        }
    }
}
