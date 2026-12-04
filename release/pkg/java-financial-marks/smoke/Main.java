import emon.api.Engine;
import emon.api.Input;
import emon.api.Options;
import emon.marks.financial.FinancialEmbedding;
import emon.marks.financial.FinancialEmbeddingRecognizer;
import emon.marks.financial.FinancialEmbeddingRecognizer.Rule;
import emon.marks.financial.FinancialEmbeddingRecognizer.Term;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

public class Main {
    public static void main(String[] args) throws Exception {
        var input = Input.bytes(Files.readAllBytes(Path.of(args[0])));
        var model = new Engine(Options.Config.defaults()).convert(List.of(input), Options.defaults());
        var recognizer = FinancialEmbeddingRecognizer.createDefault(Map.of(
            "date", new Rule(List.of(new Term("Date", 0.99)))));
        var pass = recognizer.adapter("financial");
        var opts = new Options.Json();
        String original = model.toJson(opts);
        var marked = pass.annotate(model);
        String json = marked.toJson(opts);
        if (!json.contains("\"tag\":\"date\",\"source\":\"financial\",\"start\":0,\"length\":4")
            || !marked.toHtml(new Options.Html()).contains("&quot;tag&quot;:&quot;date&quot;")
            || original.contains("\"marks\":") || !original.equals(model.toJson(opts))
            || !json.equals(pass.annotate(marked).toJson(opts))) {
            throw new AssertionError("Unexpected projection marks in native JSON or HTML");
        }
        if (FinancialEmbedding.class.getResource("FinancialMarkPack.class") != null) {
            throw new AssertionError("The product package contains the historical classifier");
        }
        System.out.println("Bundled Java projection invoice JSON and HTML checks passed");
    }
}
