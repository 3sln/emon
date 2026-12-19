package emon.marks.financial;

import emon.api.LabelScorer;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/** Recognizes printed financial labels using application-owned cosine rules. */
public final class FinancialEmbeddingRecognizer {
    /** Text to embed and its inclusive cosine cutoff in [-1, 1]. */
    public record Term(String text, double minCosine) {}

    /** Match any include term and no exclude terms. */
    public record Rule(List<Term> include, List<Term> exclude) {
        public Rule(List<Term> include) {
            this(include, List.of());
        }
    }

    public record Match(String tag, double confidence, String term) {}

    private record EncodedTerm(String text, int[] vector, double minCosine) {
        double score(int[] candidate) {
            return LabelScorer.cosine(candidate, vector);
        }
    }

    private record EncodedRule(String tag, List<EncodedTerm> include, List<EncodedTerm> exclude) {}

    private final FinancialEmbedding embedding;
    private final List<EncodedRule> rules;
    private final List<String> outputTags;
    private final boolean ocrFold;

    private FinancialEmbeddingRecognizer(FinancialEmbedding embedding, List<EncodedRule> rules, boolean ocrFold) {
        this.embedding = embedding;
        this.ocrFold = ocrFold;
        this.rules = List.copyOf(rules);
        outputTags = rules.stream().map(EncodedRule::tag).toList();
    }

    /** Validate the configuration and encode all terms once. */
    public static FinancialEmbeddingRecognizer create(FinancialEmbedding embedding, Map<String, Rule> mark) {
        return create(embedding, mark, true);
    }

    public static FinancialEmbeddingRecognizer create(FinancialEmbedding embedding, Map<String, Rule> mark, boolean ocrFold) {
        Objects.requireNonNull(embedding, "embedding");
        if (mark == null || mark.isEmpty()) throw new IllegalArgumentException("Expected a nonempty mark map");
        var rules = new ArrayList<EncodedRule>();
        for (var entry : mark.entrySet()) {
            String tag = entry.getKey();
            Rule rule = entry.getValue();
            if (tag == null || !tag.matches("[A-Za-z0-9][A-Za-z0-9._:/-]*") || rule == null) {
                throw new IllegalArgumentException("Invalid configuration for " + tag);
            }
            rules.add(new EncodedRule(tag, encode(embedding, rule.include(), tag + " include", true),
                encode(embedding, rule.exclude(), tag + " exclude", false)));
        }
        return new FinancialEmbeddingRecognizer(embedding, rules, ocrFold);
    }

    /** Configure a recognizer with the projection bundled in the add-on. */
    public static FinancialEmbeddingRecognizer createDefault(Map<String, Rule> mark) throws IOException {
        return create(FinancialEmbedding.loadDefault(), mark);
    }

    /** Return the immutable list of configured output tags. */
    public List<String> outputTags() {
        return outputTags;
    }

    /** Evaluate the candidate's printed text and return every qualifying tag. */
    public List<String> recognize(String text) {
        return matches(text).stream().map(Match::tag).toList();
    }

    public List<Match> matches(String text) {
        int[] candidate = embedding.vectors(text, ocrFold);
        if (candidate.length == 0) return List.of();
        List<Match> matches = new ArrayList<>();
        for (EncodedRule rule : rules) {
            if (rule.exclude().stream().anyMatch(term -> term.score(candidate) >= term.minCosine())) continue;
            EncodedTerm best = null;
            double confidence = -2;
            for (EncodedTerm term : rule.include()) {
                double score = term.score(candidate);
                if (score >= term.minCosine() && score > confidence) {
                    best = term;
                    confidence = score;
                }
            }
            if (best != null) matches.add(new Match(rule.tag(), Math.max(0, confidence), best.text()));
        }
        return List.copyOf(matches);
    }

    /** Bind a named source for live Model annotation. */
    public FinancialMarkAdapter adapter(String source) {
        return FinancialMarkAdapter.scored(source, this::matches);
    }

    private static List<EncodedTerm> encode(FinancialEmbedding embedding, List<Term> terms, String name, boolean required) {
        if (terms == null || (required && terms.isEmpty())) throw new IllegalArgumentException("Expected terms for " + name);
        var encoded = new ArrayList<EncodedTerm>();
        for (Term term : terms) {
            if (term == null || term.text() == null || term.text().isBlank()) {
                throw new IllegalArgumentException("Expected term text for " + name);
            }
            double cutoff = term.minCosine();
            if (!Double.isFinite(cutoff) || cutoff < -1 || cutoff > 1) {
                throw new IllegalArgumentException("Expected a cosine cutoff in [-1, 1] for " + name);
            }
            int[] vector = embedding.vectors(term.text(), false);
            if (vector.length == 0) throw new IllegalArgumentException("Cannot embed a term for " + name);
            encoded.add(new EncodedTerm(term.text(), vector, cutoff));
        }
        return List.copyOf(encoded);
    }
}
