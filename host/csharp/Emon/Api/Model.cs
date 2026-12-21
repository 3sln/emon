// THE MODEL, C# host (DEVLOG P9.2; SPEC 3.9, 4, 5). The twin of `host/java/emon/api/Model.java`, `host/go/model.go` and the
// Model half of `host/rust/src/engine.rs`.
//
// The Model is the seven arenas of SPEC 3.8, owned; `Node` is a (Model, index) pair and never copies (SPEC 3.9). Every
// accessor is a kin one (`node-kind`, `node-first-child`, ...): this layer renames and iterates, it decides nothing. A
// Model is read-only after convert. Models that share the document arenas also share their lock. Each Model keeps its
// own mark overlay.
//
// The generated classes (`emon.Model` is kin's `emon.model`) are always written fully qualified here: this class's own
// name is the same.

namespace emon.Api;

#nullable enable annotations

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

/// <summary>A label on a heading, paragraph, or cell. Start and Length count Unicode scalar values in its plain text.</summary>
public readonly struct Mark {
    public readonly int NodeId, Start, Length;
    public readonly string Tag, Source;
    public readonly double? Confidence;
    public readonly string? Term;

    public Mark(int nodeId, int start, int length, string tag, string source, double? confidence = null)
        : this(nodeId, start, length, tag, source, confidence, null) {}

    public Mark(int nodeId, int start, int length, string tag, string source, double? confidence, string? term) {
        NodeId = nodeId;
        Start = start;
        Length = length;
        Tag = tag;
        Source = source;
        Confidence = confidence;
        Term = term;
    }
}

/// <summary>A mark candidate: a short printed text of a heading, paragraph or cell that a mark recognizer is offered
/// (SPEC 4.4). Start and Length count Unicode scalar values in the node's plain text; Text is that span.</summary>
public readonly record struct MarkCandidate(int NodeId, int Start, int Length, string Text);

public sealed class Model {
    internal readonly object Lock;
    internal readonly emon.Enctx.Arenas A;
    internal readonly string EvidenceText;
    internal readonly Intake IntakeInfo;
    private readonly emon.Enctx.MarkOverlay overlay;

    internal Model(emon.Enctx.Arenas a, string evidence, Intake intake) : this(a, evidence, intake, new object(), null) {}

    private Model(emon.Enctx.Arenas a, string evidence, Intake intake, object sharedLock, emon.Enctx.MarkOverlay overlay) {
        this.A = a;
        this.EvidenceText = evidence;
        this.IntakeInfo = intake;
        this.Lock = sharedLock;
        this.overlay = overlay;
    }

    internal static string TextOf(emon.Port.Cells c, int start, int n) {
        var sb = new System.Text.StringBuilder();
        for (int i = start; i < start + n; i++) {
            emon.Port.TextCp(sb, emon.Model.TextAt(c, i));
        }
        return sb.ToString();
    }

    // ------------------------------------------------------------------ small value types

    /// <summary>A node's kind, by kin's own table (`emon.model` `nk`): `Name()` is the JSON `kind`.</summary>
    public sealed class Kind {
        public readonly int Code;

        public Kind(int code) {
            this.Code = code;
        }

        /// <summary>The JSON `kind`.</summary>
        public string Name() {
            var sb = new System.Text.StringBuilder();
            emon.Model.NkEmitName(sb, Code);
            return sb.ToString();
        }

        /// <summary>The kind with this JSON name (`"paragraph"`), if there is one; null otherwise.</summary>
        public static Kind Named(string name) {
            for (int k = 1; k <= emon.Model.NkInitial(); k++) {
                if (new Kind(k).Name() == name) {
                    return new Kind(k);
                }
            }
            return null;
        }

        public override bool Equals(object o) {
            return o is Kind && ((Kind) o).Code == Code;
        }

        public override int GetHashCode() {
            return Code;
        }
    }

    /// <summary>A page of the Model's page table (SPEC 3.7). Sizes are in centipoints (1/100 point), as displayed.</summary>
    public sealed class Page {
        public int Number;
        public string Label = "";
        public bool HasLabel;
        public int Width, Height, Rotation;
        public string Kind = "";
    }

    /// <summary>A region of a node: a page and a box in centipoints, origin top left of the displayed page.</summary>
    public sealed class Region {
        public readonly int Page, X0, Y0, X1, Y1;

        internal Region(int page, int x0, int y0, int x1, int y1) {
            this.Page = page;
            this.X0 = x0;
            this.Y0 = y0;
            this.X1 = x1;
            this.Y1 = y1;
        }
    }

    /// <summary>Which field of an Attr is meant (kin's `av-*`).</summary>
    public enum AttrKind {
        Int, Text, Node, Bool
    }

    /// <summary>An attribute's typed value.</summary>
    public sealed class Attr {
        public AttrKind Kind = AttrKind.Int;
        public int IntValue;
        public string Text = "";
        public int Node;
        public bool Bool;
    }

    /// <summary>An entry of the ledger of dropped content (SPEC 3.7). Java's nested `Dropped`: renamed, since `Dropped()` is the method.</summary>
    public sealed class DroppedItem {
        public string Reason = "";
        public int Page;
        public Region Region;
        public string Text = "";
    }

    /// <summary>One use of an asset: the node and the page region its pixels map to.</summary>
    public sealed class AssetUse {
        public readonly int Node;
        public readonly Region Region;

        internal AssetUse(int node, Region region) {
            this.Node = node;
            this.Region = region;
        }
    }

    /// <summary>One asset as a file for the caller to write beside the HTML: its name, media type and bytes.</summary>
    public sealed class AssetFile {
        public readonly string Name, MediaType;
        public readonly byte[] Bytes;

        internal AssetFile(string name, string mediaType, byte[] bytes) {
            this.Name = name;
            this.MediaType = mediaType;
            this.Bytes = bytes;
        }
    }

    // ------------------------------------------------------------------ the Model

    private static readonly Regex MarkIdentifier = new Regex(@"\A[A-Za-z0-9][A-Za-z0-9._:/-]*\z");

    private static (int Start, int Length) AppendMarkText(emon.Port.Cells cells, string value) {
        int start = emon.Port.CellsLen(cells);
        if (value.Length > int.MaxValue - start) {
            throw new ArgumentException("Mark overlay exceeds the supported size.");
        }
        foreach (var rune in value.EnumerateRunes()) {
            emon.Port.CellsPush(cells, rune.Value);
        }
        return (start, emon.Port.CellsLen(cells) - start);
    }

    private static string MarkConfidence(double value) {
        if (value == 0.0) {
            return "0";
        }
        string number = value.ToString("R", CultureInfo.InvariantCulture);
        int exponentAt = number.IndexOf('E');
        if (exponentAt < 0) {
            return number;
        }
        // Expand the round-trip spelling to the decimal form used by the serializers.
        int exponent = int.Parse(number.AsSpan(exponentAt + 1), CultureInfo.InvariantCulture);
        return "0." + new string('0', -exponent - 1) + number.Substring(0, exponentAt).Replace(".", "");
    }

    /// <summary>The mark candidates of one block of text: its short runs of words between line breaks, the text breaks
    /// (scalar offsets, as the Model JSON's <c>textBreaks</c>), wide gaps, strong punctuation and values. Each carries
    /// <paramref name="nodeId"/> as given. Breaks that do not rise strictly inside the text are ignored.</summary>
    public static IReadOnlyList<MarkCandidate> MarkCandidates(int nodeId, string text, IReadOnlyList<int> textBreaks) {
        return SavedMarkCandidates(nodeId, text, textBreaks, Array.Empty<int>(), Array.Empty<int>(), false);
    }

    /// <summary>Find candidates in a saved text block with flattened line and region rows in centipoints.</summary>
    public static IReadOnlyList<MarkCandidate> SavedMarkCandidates(int nodeId, string text, IReadOnlyList<int> textBreaks,
        IReadOnlyList<int> lines, IReadOnlyList<int> regions, bool cell) {
        ArgumentNullException.ThrowIfNull(text);
        ArgumentNullException.ThrowIfNull(textBreaks);
        emon.Port.Cells cps = emon.Port.NewCells(), breaks = emon.Port.NewCells(), output = emon.Port.NewCells(), work = emon.Port.NewCells();
        for (int i = 0; i < text.Length; i += char.IsSurrogatePair(text, i) ? 2 : 1) {
            emon.Port.CellsPush(cps, char.IsSurrogate(text, i) && !char.IsSurrogatePair(text, i) ? 0xFFFD : char.ConvertToUtf32(text, i));
        }
        foreach (int b in textBreaks) {
            emon.Port.CellsPush(breaks, b);
        }
        var lineCells = emon.Port.NewCells();
        var regionCells = emon.Port.NewCells();
        var saved = emon.Port.NewCells();
        foreach (int value in lines) emon.Port.CellsPush(lineCells, value);
        foreach (int value in regions) emon.Port.CellsPush(regionCells, value);
        emon.Markspan.MsSavedBreaks(cps, breaks, lineCells, regionCells, cell, saved);
        breaks = saved;
        int count = emon.Markspan.MsCandidates(cps, 0, emon.Port.CellsLen(cps), breaks, 0, emon.Port.CellsLen(breaks), output, work);
        var result = new List<MarkCandidate>(count);
        for (int k = 0; k < count; k++) {
            int start = emon.Port.CellsAt(output, 2 * k), length = emon.Port.CellsAt(output, 2 * k + 1);
            result.Add(new MarkCandidate(nodeId, start, length, TextOf(cps, start, length)));
        }
        return result;
    }

    /// <summary>The mark candidates of every heading, paragraph and cell, in node order: what the static
    /// <c>MarkCandidates</c> gives for each one's text and the layout breaks the Model holds for it.</summary>
    public IReadOnlyList<MarkCandidate> MarkCandidates() {
        lock (Lock) {
            emon.Port.Cells output = emon.Port.NewCells(), breaks = emon.Port.NewCells(), work = emon.Port.NewCells();
            int count = emon.Markspan.MsModelCandidates(A.Nodes, A.Attrs, A.Regions, A.Text, output, breaks, work);
            var result = new List<MarkCandidate>(count);
            for (int k = 0; k < count; k++) {
                int id = emon.Port.CellsAt(output, 3 * k), start = emon.Port.CellsAt(output, 3 * k + 1), length = emon.Port.CellsAt(output, 3 * k + 2);
                result.Add(new MarkCandidate(id, start, length, TextOf(A.Text, emon.Model.NodeTextStart(A.Nodes, id) + start, length)));
            }
            return result;
        }
    }

    /// <summary>Return an independent Model with these marks. An empty list clears the marks.</summary>
    /// <remarks>Marks on each node are ordered by start, with input order breaking ties.</remarks>
    public Model WithMarks(IReadOnlyList<Mark> marks) {
        ArgumentNullException.ThrowIfNull(marks);
        if (marks.Count == 0) {
            return new Model(A, EvidenceText, IntakeInfo, Lock, null);
        }

        var next = new emon.Enctx.MarkOverlay();
        int nodeCount = NodeCount(), previousNode = -1, textLength = 0;
        foreach (Mark mark in marks.OrderBy(entry => entry.NodeId).ThenBy(entry => entry.Start)) {
            int id = mark.NodeId;
            if (id < 0 || id >= nodeCount) {
                throw new ArgumentException($"Node {id} cannot carry marks.", nameof(marks));
            }
            if (id != previousNode) {
                var node = new Node(this, id);
                int kind = node.Kind().Code;
                if (kind != emon.Model.NkHeading() && kind != emon.Model.NkParagraph() && kind != emon.Model.NkCell() && kind != emon.Model.NkTerm() && kind != emon.Model.NkDefinition()) {
                    throw new ArgumentException($"Node {id} cannot carry marks.", nameof(marks));
                }
                textLength = 0;
                foreach (var rune in node.Text().EnumerateRunes()) {
                    textLength++;
                }
                previousNode = id;
            }
            if (mark.Start < 0 || mark.Length <= 0 || (long) mark.Start + mark.Length > textLength) {
                throw new ArgumentOutOfRangeException(nameof(marks), $"Mark span falls outside the text of node {id}.");
            }
            if (mark.Tag == null || mark.Source == null || !MarkIdentifier.IsMatch(mark.Tag) || !MarkIdentifier.IsMatch(mark.Source)) {
                throw new ArgumentException("Invalid mark tag or source identifier.", nameof(marks));
            }
            var (tag, tagLength) = AppendMarkText(next.Text, mark.Tag);
            var (source, sourceLength) = AppendMarkText(next.Text, mark.Source);
            var (confidence, confidenceLength) = (-1, 0);
            if (mark.Confidence.HasValue) {
                double value = mark.Confidence.Value;
                if (!(value >= 0.0 && value <= 1.0)) {
                    throw new ArgumentOutOfRangeException(nameof(marks), "Mark confidence must be a finite number between 0 and 1.");
                }
                (confidence, confidenceLength) = AppendMarkText(next.Text, MarkConfidence(value));
            }
            var (term, termLength) = mark.Term == null ? (-1, 0) : AppendMarkText(next.Text, mark.Term);
            if (emon.Marks.MoAddTerm(next, id, mark.Start, mark.Length, tag, tagLength, source, sourceLength, confidence, confidenceLength, term, termLength) != 0) {
                throw new ArgumentException("Mark overlay exceeds the supported size.", nameof(marks));
            }
        }
        return new Model(A, EvidenceText, IntakeInfo, Lock, next);
    }

    /// <summary>Look up a facet owner by document ID. Invalid IDs return null.</summary>
    public Node? Node(int id) {
        return id >= 0 && id < NodeCount() ? new Node(this, id) : null;
    }

    /// <summary>The document node.</summary>
    public Node Root() {
        return new Node(this, 0);
    }

    /// <summary>What stage 0 said of the input this Model was made from.</summary>
    public Intake Source() {
        return IntakeInfo;
    }

    /// <summary>The number of nodes.</summary>
    public int NodeCount() {
        lock (Lock) {
            return emon.Model.NodeCount(A.Nodes);
        }
    }

    /// <summary>The page table.</summary>
    public List<Page> Pages() {
        var outp = new List<Page>();
        lock (Lock) {
            for (int p = 0; p < emon.Model.PageCount(A.Pages); p++) {
                int ls = emon.Model.PageLabelStart(A.Pages, p), ll = emon.Model.PageLabelLen(A.Pages, p);
                var kind = new System.Text.StringBuilder();
                emon.Model.PkEmitName(kind, emon.Model.PageKind(A.Pages, p));
                var pg = new Page();
                pg.Number = emon.Model.PageNumber(A.Pages, p);
                pg.Width = emon.Model.PageW(A.Pages, p);
                pg.Height = emon.Model.PageH(A.Pages, p);
                pg.Rotation = emon.Model.PageRot(A.Pages, p);
                pg.Kind = kind.ToString();
                if (ls >= 0) {
                    pg.Label = Model.TextOf(A.Text, ls, ll);
                    pg.HasLabel = true;
                }
                outp.Add(pg);
            }
        }
        return outp;
    }

    /// <summary>The furniture templates (SPEC 3.7): the top-level `furniture` nodes, in order.</summary>
    public List<Node> Furniture() {
        var ids = new List<int>();
        lock (Lock) {
            for (int n = 0; n < emon.Model.NodeCount(A.Nodes); n++) {
                if (emon.Model.NodeKind(A.Nodes, n) == emon.Model.NkFurniture() && emon.Model.NodeParent(A.Nodes, n) == -1) {
                    ids.Add(n);
                }
            }
        }
        return NodesOf(ids);
    }

    internal List<Node> NodesOf(List<int> ids) {
        var outp = new List<Node>(ids.Count);
        foreach (int n in ids) {
            outp.Add(new Node(this, n));
        }
        return outp;
    }

    /// <summary>The ledger of dropped content.</summary>
    public List<DroppedItem> Dropped() {
        var outp = new List<DroppedItem>();
        lock (Lock) {
            emon.Port.Cells l = A.Ledger;
            for (int i = 0; i < emon.Model.LedgerCount(l); i++) {
                var reason = new System.Text.StringBuilder();
                emon.Model.DrEmitName(reason, emon.Model.LedgerReason(l, i));
                int ts = emon.Model.LedgerTextStart(l, i), tl = emon.Model.LedgerTextLen(l, i);
                var d = new DroppedItem();
                d.Reason = reason.ToString();
                d.Page = emon.Model.LedgerPage(l, i);
                d.Region = new Region(emon.Model.LedgerPage(l, i), emon.Model.LedgerX0(l, i), emon.Model.LedgerY0(l, i),
                    emon.Model.LedgerX1(l, i), emon.Model.LedgerY1(l, i));
                if (ts >= 0) {
                    d.Text = Model.TextOf(A.Text, ts, tl);
                }
                outp.Add(d);
            }
        }
        return outp;
    }

    /// <summary>Every node of a kind, in document order (the arena is in preorder: `model-check` says so).</summary>
    public List<Node> Find(Kind kind) {
        var ids = new List<int>();
        lock (Lock) {
            for (int n = 0; n < emon.Model.NodeCount(A.Nodes); n++) {
                if (emon.Model.NodeKind(A.Nodes, n) == kind.Code) {
                    ids.Add(n);
                }
            }
        }
        return NodesOf(ids);
    }

    /// <summary>The text layer's evidence dump, when <c>Options.KeepEvidence</c> asked for it; null otherwise.</summary>
    public string Evidence() {
        return EvidenceText;
    }

    /// <summary>SPEC 4's canonical JSON.</summary>
    public string ToJson(Options.Json o) {
        var sb = new System.Text.StringBuilder();
        lock (Lock) {
            if (overlay == null) {
                emon.Json.JsEmit(sb, o.Pretty ? 1 : 0, A.Nodes, A.Attrs, A.Regions, A.Text, A.Pages, A.Ledger, A.Layout, A.Assets, A.Uses);
            } else {
                emon.Json.JsEmitMarked(sb, o.Pretty ? 1 : 0, A.Nodes, A.Attrs, A.Regions, A.Text, A.Pages, A.Ledger, A.Layout, A.Assets, A.Uses, overlay);
            }
        }
        return sb.ToString();
    }

    /// <summary>SPEC 5's HTML for crawlers.</summary>
    public string ToHtml(Options.Html o) {
        long[] bb = o.Bits();
        var sb = new System.Text.StringBuilder();
        emon.Port.Cells prefix = emon.Port.NewCells();
        foreach (System.Text.Rune r in o.AssetPrefix.EnumerateRunes()) {
            emon.Port.CellsPush(prefix, r.Value);
        }
        lock (Lock) {
            if (overlay == null) {
                emon.Html.HtmlEmit(sb, (int) bb[0], (int) bb[1], A.Nodes, A.Attrs, A.Regions, A.Text, A.Pages, A.Ledger, A.Layout, A.Assets, A.Uses, A.Abytes, prefix);
            } else {
                emon.Html.HtmlEmitMarked(sb, (int) bb[0], (int) bb[1], A.Nodes, A.Attrs, A.Regions, A.Text, A.Pages, A.Ledger, A.Layout, A.Assets, A.Uses, A.Abytes, prefix, overlay);
            }
        }
        return sb.ToString();
    }

    /// <summary>The same, by an `Output` value.</summary>
    public string Serialize(Options.Output o) {
        if (o.Html != null) {
            return ToHtml(o.Html);
        }
        if (o.Json != null) {
            return ToJson(o.Json);
        }
        return ToJson(new Options.Json());
    }

    // ------------------------------------------------------------------ assets (P3.13, SPEC 10.11, D117)
    //
    // An asset is a picture the Model carries beside its tree: a `figure` or `seal` whose content is one image the
    // document embeds (its original JPEG bytes, or its pixels as the canonical PNG). The bytes live in the Model (kin's
    // `abytes`); `Bytes()` copies them out (the arenas sit behind a lock). Nothing here exists unless `Options.Assets` was on.
    // The view type is the top-level `emon.Api.Asset` (in Asset.cs): a nested `Asset` could not share a name with `Asset(int)`.

    /// <summary>The asset table, in admission order; empty unless <c>Options.Assets</c> was on.</summary>
    public List<Asset> Assets() {
        int n;
        lock (Lock) {
            n = emon.Model.AssetCount(A.Assets);
        }
        var outp = new List<Asset>(n);
        for (int id = 0; id < n; id++) {
            outp.Add(new Asset(this, id));
        }
        return outp;
    }

    /// <summary>The asset with this id, or null.</summary>
    public Asset Asset(int id) {
        int n;
        lock (Lock) {
            n = emon.Model.AssetCount(A.Assets);
        }
        return id < 0 || id >= n ? null : new Asset(this, id);
    }

    /// <summary>The sidecar: every asset's file name, media type and bytes, for the caller to write beside the HTML (`external`).</summary>
    public List<AssetFile> AssetFiles() {
        var outp = new List<AssetFile>();
        foreach (Asset x in Assets()) {
            outp.Add(new AssetFile(x.Name(), x.MediaType(), x.Bytes()));
        }
        return outp;
    }
}
