using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using emon.Api;
using emon.FinancialMarks;

var recognizer = FinancialEmbeddingRecognizer.CreateDefault(new Dictionary<string, FinancialEmbeddingRule> {
    ["date"] = new(new[] { new FinancialEmbeddingTerm("Date", 0.99) }),
});
var engine = new Engine(Options.Config.Defaults());
var model = engine.Convert(new List<Input> { Input.Bytes(File.ReadAllBytes(args[0])) }, Options.Defaults());
var options = new Options.Json();
var original = model.ToJson(options);
var marked = recognizer.Annotate(model, "financial");
string json = marked.ToJson(options);
if (!json.Contains("\"tag\":\"date\",\"source\":\"financial\",\"start\":0,\"length\":4") ||
    !marked.ToHtml(new Options.Html()).Contains("&quot;tag&quot;:&quot;date&quot;") ||
    original.Contains("\"marks\":") || original != model.ToJson(options) ||
    json != recognizer.Annotate(marked, "financial").ToJson(options)) {
    throw new InvalidOperationException("Unexpected projection marks in native JSON or HTML.");
}

const string resourcePrefix = "Emon.FinancialMarks.Model.";
var addon = typeof(FinancialEmbedding).Assembly;
if (typeof(Model).Assembly.GetManifestResourceNames().Any(name => name.StartsWith(resourcePrefix, StringComparison.Ordinal)) ||
    addon.GetManifestResourceNames().Count(name => name.StartsWith(resourcePrefix, StringComparison.Ordinal)) != 2 ||
    addon.GetType("emon.FinancialMarks.FinancialMarkPack") != null) {
    throw new InvalidOperationException("Unexpected financial pack or classifier placement.");
}

Console.WriteLine("Bundled .NET projection annotated invoice JSON and HTML");
