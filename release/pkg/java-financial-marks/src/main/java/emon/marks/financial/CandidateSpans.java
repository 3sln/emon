package emon.marks.financial;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Label boundaries compatible with the standalone JavaScript marks collector. */
final class CandidateSpans {
    private static final int CANDIDATE_LIMIT = LabelFeatures.LABEL_LIMIT * 2 + 64;
    private static final String SPACE_SCALARS = "\\t\\n\\x0b\\f\\r \\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000\\ufeff";
    private static final String SPACE = "[" + SPACE_SCALARS + "]";
    private static final String CURRENCY = "(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)";
    private static final String PAREN_CURRENCY = "\\(" + SPACE + "*" + CURRENCY + "\\.?" + SPACE + "*\\)";
    private static final String AMOUNT = "[+−-]?\\p{Nd}+(?:[.,\\u00a0\\u202f ]\\p{Nd}{3})*(?:" + SPACE + "*[.,]" + SPACE + "*\\p{Nd}{1,3})?";
    private static final Pattern LABELED_AMOUNT = Pattern.compile(
        "\\A([^\\n\\r\\u2028\\u2029]*?)(?:" + SPACE + "+(?:(?:" + CURRENCY + "\\.?|" + PAREN_CURRENCY + ")" + SPACE
        + "*)?|" + SPACE + "*\\p{Sc}" + SPACE + "*)" + AMOUNT + "(?:" + SPACE + "*\\p{Sc}|" + SPACE + "+" + CURRENCY
        + "\\.?)?\\z", Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE);
    private static final Pattern TRAILING_CURRENCY_HINT = Pattern.compile(
        SPACE + "+" + PAREN_CURRENCY + "\\z", Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE);
    private static final String DIGITS = "\\p{Nd}++";
    private static final String COLON_RUN = "(?::" + DIGITS + ")++";
    private static final String NUMERIC_SUFFIX = "(?:[A-Za-z]" + DIGITS + COLON_RUN + ")?";
    private static final String END_OF_RUN = "(?![\\p{L}\\p{N}:])";
    // Check each slash-style endpoint before continuing. Possessive repetition keeps long runs off the regex stack.
    private static final String SEPARATED_RUN = "(?:[./-]" + DIGITS + "(?=" + NUMERIC_SUFFIX + END_OF_RUN + ")){2,}+";
    private static final Pattern NUMERIC_RUN = Pattern.compile(
        "(?<![\\p{L}\\p{N}])" + DIGITS + "(?:" + SEPARATED_RUN + "|" + COLON_RUN + ")" + NUMERIC_SUFFIX + END_OF_RUN);
    private static final Pattern REFERENCE = Pattern.compile("(?<![^ \\t])([\\p{L}\\p{N}./:-]+)[ \\t]+(?=[ \\t—–|]*\\p{L})");
    private static final Pattern LINE = Pattern.compile("[^\\r\\n]+");
    private static final Pattern LETTER = Pattern.compile("\\p{L}");
    private static final Pattern NUMBER = Pattern.compile("\\p{N}");
    private static final Pattern INDENT = Pattern.compile("[" + SPACE_SCALARS + ",;|·—–]+");
    private static final Pattern COLON = Pattern.compile("[:：]");
    private static final Pattern EQUALS_LABEL = Pattern.compile(
        "(?:\\A|=)[ \\t]*([\\p{L}\\p{M}]{2,}(?:[ \\t]+[\\p{L}\\p{M}]+){0,3})[ \\t]+(?==)");
    private static final Pattern QUANTITY_PREFIX = Pattern.compile("\\A\\p{Nd}{1,2}[ \\t]+(?=\\p{L})");
    private static final String COLUMN_WORD = "[\\p{L}\\p{M}]{2,24}";
    private static final Pattern SLASH_FIELD = Pattern.compile("\\p{Nd}{1,16}[ \\t]+/[ \\t]+(" + COLUMN_WORD
        + "(?:[ \\t]+" + COLUMN_WORD + "){0,3})(?:[ \\t]*[:：])?[ \\t]*\\z");
    private static final Pattern COLUMN_LABEL = Pattern.compile("(" + COLUMN_WORD + ")[ \\t]*");
    private static final Pattern HEADER_VALUES = Pattern.compile(COLUMN_WORD + "(?:[ \\t]+" + COLUMN_WORD
        + "){0,5}[ \\t]+\\p{Nd}{1,4}(?:[./-]\\p{Nd}{1,4}){2}[ \\t]+\\p{Nd}{1,2}:\\p{Nd}{2}(?::\\p{Nd}{2})?[ \\t]+(?=\\p{Nd})");

    record Span(String text, int start, int length) {}
    private record SpanKey(int start, int length) {}

    private CandidateSpans() {}

    static List<Span> labels(String text) {
        List<Span> result = new ArrayList<>();
        collectLabels(result, text, 0);
        return result;
    }

    static List<Span> labels(String text, Object textBreaks) {
        return labels(text, textBreaks, false);
    }

    static List<Span> labels(String text, Object textBreaks, boolean cell) {
        int[] offsets = validBreaks(text, textBreaks);
        List<Span> result = labels(text);
        boolean equals = text.indexOf('=') >= 0;
        if (offsets.length == 0 && !equals) {
            return result;
        }
        List<Span> suffix = List.of();
        if (offsets.length > 0 && cell && text.indexOf('\r') < 0 && text.indexOf('\n') < 0) {
            Matcher quantity = QUANTITY_PREFIX.matcher(text);
            if (quantity.lookingAt() && text.codePointCount(0, quantity.end()) == offsets[0]) {
                suffix = new ArrayList<>();
                collectLabels(suffix, text.substring(quantity.end()), offsets[0]);
                for (Span span : suffix) {
                    if (span.start() == offsets[0]) {
                        int end = span.start() + span.length();
                        result.removeIf(ordinary -> ordinary.start() == 0 && ordinary.length() == end);
                    }
                }
            }
        }
        Set<SpanKey> seen = new HashSet<>();
        for (Span span : result) {
            seen.add(new SpanKey(span.start(), span.length()));
        }
        if (equals) {
            collectEquals(result, seen, text);
        }
        if (offsets.length > 0) {
            appendNew(result, seen, suffix);
            collectLayoutFragments(result, seen, text, offsets);
            collectPairedLeadingLabels(result, seen, text, offsets);
        }
        return result;
    }

    private static int[] validBreaks(String text, Object textBreaks) {
        if (!(textBreaks instanceof List<?> breaks) || breaks.isEmpty()) {
            return new int[0];
        }
        int length = text.codePointCount(0, text.length());
        if (breaks.size() >= length) {
            return new int[0];
        }

        int[] offsets = new int[breaks.size()];
        int previous = 0;
        int count = 0;
        for (Object value : breaks) {
            if (!(value instanceof Number number)) {
                return new int[0];
            }
            double scalar = number.doubleValue();
            int offset = (int) scalar;
            if (offset != scalar || offset <= previous || offset >= length) {
                return new int[0];
            }
            offsets[count++] = offset;
            previous = offset;
        }

        return offsets;
    }

    private static void collectLayoutFragments(List<Span> result, Set<SpanKey> seen, String text, int[] offsets) {
        int charStart = 0;
        int scalarStart = 0;
        for (int scalarEnd : offsets) {
            int charEnd = text.offsetByCodePoints(charStart, scalarEnd - scalarStart);
            collectLayout(result, seen, text.substring(charStart, charEnd), scalarStart);
            charStart = charEnd;
            scalarStart = scalarEnd;
        }
        collectLayout(result, seen, text.substring(charStart), scalarStart);
    }

    private static void collectPairedLeadingLabels(List<Span> result, Set<SpanKey> seen, String text, int[] offsets) {
        if (offsets.length < 3) {
            return;
        }
        int second = text.offsetByCodePoints(0, offsets[0]);
        int tail = text.offsetByCodePoints(second, offsets[1] - offsets[0]);
        Matcher firstLabel = COLUMN_LABEL.matcher(text).region(0, second);
        Matcher secondLabel = COLUMN_LABEL.matcher(text).region(second, tail);
        // A merged row of header text and structured values can still have two distinct leading labels.
        if (firstLabel.matches() && secondLabel.matches() && HEADER_VALUES.matcher(text).region(tail, text.length()).lookingAt()) {
            String first = firstLabel.group(1);
            String next = secondLabel.group(1);
            appendNew(result, seen, List.of(new Span(first, 0, first.codePointCount(0, first.length())),
                new Span(next, offsets[0], next.codePointCount(0, next.length()))));
        }
    }

    private static void collectEquals(List<Span> result, Set<SpanKey> seen, String text) {
        Matcher lines = LINE.matcher(text);
        int previous = 0;
        int scalar = 0;
        while (lines.find()) {
            scalar += text.codePointCount(previous, lines.start());
            String line = lines.group();
            Matcher fields = EQUALS_LABEL.matcher(line);
            List<Span> candidates = new ArrayList<>();
            int cursor = 0;
            int position = scalar;
            int fieldCount = 0;
            while (fields.find()) {
                ++fieldCount;
                String label = fields.group(1);
                position += line.codePointCount(cursor, fields.start(1));
                cursor = fields.start(1);
                int length = label.codePointCount(0, label.length());
                if (length <= LabelFeatures.LABEL_LIMIT) {
                    candidates.add(new Span(label, position, length));
                }
            }
            if (fieldCount >= 2) {
                appendNew(result, seen, candidates);
            }
            previous = lines.start();
        }
    }

    private static void appendNew(List<Span> result, Set<SpanKey> seen, List<Span> candidates) {
        for (Span candidate : candidates) {
            if (seen.add(new SpanKey(candidate.start(), candidate.length()))) {
                result.add(candidate);
            }
        }
    }

    private static void collectLayout(List<Span> result, Set<SpanKey> seen, String fragment, int scalarStart) {
        List<Span> candidates = new ArrayList<>();
        collectLabels(candidates, fragment, scalarStart);
        int tailChar = 0;
        int tailScalar = scalarStart;
        for (Span candidate : candidates) {
            SpanKey key = new SpanKey(candidate.start(), candidate.length());
            if (seen.contains(key)) {
                continue;
            }
            String label = candidate.text();
            char last = label.charAt(label.length() - 1);
            boolean anchored = last == ':' || last == '：' || last == '.' || last == '．';
            if (!anchored) {
                int end = candidate.start() + candidate.length();
                tailChar = fragment.offsetByCodePoints(tailChar, end - tailScalar);
                tailScalar = end;
                int next = tailChar;
                while (next < fragment.length() && (fragment.charAt(next) == ' ' || fragment.charAt(next) == '\t')) {
                    ++next;
                }
                anchored = next < fragment.length() && (fragment.charAt(next) == ':' || fragment.charAt(next) == '：');
            }
            if (anchored) {
                seen.add(key);
                result.add(candidate);
            }
        }
    }

    private static void collectLabels(List<Span> result, String text, int scalar) {
        Matcher lines = LINE.matcher(text);
        int previous = 0;
        while (lines.find()) {
            scalar += text.codePointCount(previous, lines.start());
            String line = lines.group();
            Matcher values = NUMERIC_RUN.matcher(line);
            int start = 0;
            int search = 0;
            while (values.find(search)) {
                // Java's lookbehind can see only a surrogate half before a run.
                if (values.start() > 0 && letterOrNumber(line.codePointBefore(values.start()))) {
                    search = values.start() + Character.charCount(line.codePointAt(values.start()));
                    continue;
                }
                String beforeValue = line.substring(start, values.start());
                addLabel(result, beforeValue, scalar, true);
                addSlashField(result, beforeValue, scalar);
                scalar += line.codePointCount(start, values.end());
                start = values.end();
                search = start;
            }
            addLabel(result, line.substring(start), scalar, false);
            scalar += line.codePointCount(start, line.length());
            previous = lines.end();
        }
    }

    private static boolean letterOrNumber(int cp) {
        int type = Character.getType(cp);
        return Character.isLetterOrDigit(cp) || type == Character.LETTER_NUMBER || type == Character.OTHER_NUMBER;
    }

    private static void addSlashField(List<Span> result, String window, int scalarStart) {
        if (window.indexOf('/') < 0) {
            return;
        }
        Matcher field = SLASH_FIELD.matcher(window);
        if (!field.find()) {
            return;
        }
        // Inspect the original scalar because a lookbehind may see a surrogate half.
        if (field.start() > 0) {
            int previous = window.codePointBefore(field.start());
            if (letterOrNumber(previous) || "/.:-".indexOf(previous) >= 0) {
                return;
            }
        }
        String label = field.group(1);
        result.add(new Span(label, scalarStart + window.codePointCount(0, field.start(1)), label.codePointCount(0, label.length())));
    }

    private static void addLabel(List<Span> result, String raw, int scalar, boolean beforeNumericRun) {
        int offset = 0;
        if (beforeNumericRun) {
            Matcher reference = REFERENCE.matcher(raw);
            while (reference.find()) {
                if (NUMBER.matcher(reference.group(1)).find()) {
                    offset = reference.end();
                }
            }
            // A spaced dash can separate a printed label from the structured value.
            int dashEnd = horizontalSpaceStart(raw, offset, raw.length());
            if (dashEnd > offset + 1 && dashEnd < raw.length()) {
                char dash = raw.charAt(dashEnd - 1);
                int separatorStart = horizontalSpaceStart(raw, offset, dashEnd - 1);
                if ((dash == '—' || dash == '–') && separatorStart < dashEnd - 1) {
                    raw = raw.substring(0, separatorStart);
                }
            }
        }
        Matcher indent = INDENT.matcher(raw).region(offset, raw.length());
        if (indent.lookingAt()) {
            offset = indent.end();
        }
        String trimmed = raw.substring(offset);
        Matcher delimiters = COLON.matcher(trimmed);
        int colon = delimiters.find() ? delimiters.start() : -1;
        String left = stripEnd(colon < 0 ? trimmed : trimmed.substring(0, colon));
        if (left.length() > CANDIDATE_LIMIT) {
            return;
        }

        Matcher labeledAmount = LABELED_AMOUNT.matcher(left);
        String text = labeledAmount.matches() ? labeledAmount.group(1)
            : (colon < 0 ? left : TRAILING_CURRENCY_HINT.matcher(left).replaceFirst(""));
        int length = text.codePointCount(0, text.length());
        if (length == 0 || length > LabelFeatures.LABEL_LIMIT || !LETTER.matcher(text).find()) {
            return;
        }
        result.add(new Span(text, scalar + raw.codePointCount(0, offset), length));
    }

    private static int horizontalSpaceStart(String text, int start, int end) {
        while (end > start && (text.charAt(end - 1) == ' ' || text.charAt(end - 1) == '\t')) end--;
        return end;
    }

    private static String stripEnd(String text) {
        int end = text.length();
        while (end > 0 && space(text.charAt(end - 1))) {
            --end;
        }
        return text.substring(0, end);
    }

    private static boolean space(char c) {
        return (c >= '\t' && c <= '\r') || (c >= '\u2000' && c <= '\u200a') || switch (c) {
            case ' ', '\u00a0', '\u1680', '\u2028', '\u2029', '\u202f', '\u205f', '\u3000', '\ufeff' -> true;
            default -> false;
        };
    }
}
