using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using emon.Api;
using emon.FinancialMarks;

var recognizer = FinancialMarkPack.CreateDefaultRecognizer(
    new Dictionary<string, string[]> { ["date"] = new[] { "Date" } });
var engine = new Engine(Options.Config.Defaults());
var original = engine.Convert(new List<Input> { Input.Bytes(File.ReadAllBytes(args[0])) }, Options.Defaults());
var marked = recognizer.Annotate(original);

if (!marked.ToJson(new Options.Json()).Contains("\"tag\":\"date\",\"source\":\"financial\"") ||
    !marked.ToHtml(new Options.Html()).Contains("data-emon-marks=") ||
    original.ToJson(new Options.Json()).Contains("\"marks\":"))
{
    throw new InvalidOperationException("Expected financial marks in native JSON and HTML and an unchanged original Model.");
}

const string resourcePrefix = "Emon.FinancialMarks.Model.";
if (typeof(Model).Assembly.GetManifestResourceNames().Any(name => name.StartsWith(resourcePrefix)) ||
    typeof(FinancialMarkPack).Assembly.GetManifestResourceNames().Count(name => name.StartsWith(resourcePrefix)) != 2)
{
    throw new InvalidOperationException("Expected the model files in the financial package assembly.");
}
