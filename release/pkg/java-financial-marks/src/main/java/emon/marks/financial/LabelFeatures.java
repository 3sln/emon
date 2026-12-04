package emon.marks.financial;

import java.nio.charset.StandardCharsets;
import java.text.Normalizer;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

final class LabelFeatures {
    static final int LABEL_LIMIT = 120;

    private LabelFeatures() {}

    static String normalize(String text) {
        String nfkc = Normalizer.normalize(text, Normalizer.Form.NFKC);
        StringBuilder result = new StringBuilder();
        for (int i = 0; i < nfkc.length();) {
            int original = nfkc.codePointAt(i);
            i += Character.charCount(original);
            String folded = CaseFold.fold(original);
            for (int j = 0; j < folded.length();) {
                int scalar = folded.codePointAt(j);
                j += Character.charCount(scalar);
                int length = result.length();
                boolean trailingSpace = length > 0 && result.charAt(length - 1) == ' ';
                if (wordScalar(scalar)) {
                    if (length > 1 && trailingSpace && eastAsian(scalar) && eastAsian(result.codePointBefore(length - 1))) {
                        result.setLength(length - 1);
                    }
                    result.appendCodePoint(scalar);
                } else if (length > 0 && !trailingSpace) {
                    result.append(' ');
                }
            }
        }
        if (!result.isEmpty() && result.charAt(result.length() - 1) == ' ') {
            result.setLength(result.length() - 1);
        }
        return result.toString();
    }

    private static boolean wordScalar(int scalar) {
        return switch (Character.getType(scalar)) {
            case Character.UPPERCASE_LETTER, Character.LOWERCASE_LETTER, Character.TITLECASE_LETTER,
                Character.MODIFIER_LETTER, Character.OTHER_LETTER, Character.DECIMAL_DIGIT_NUMBER,
                Character.LETTER_NUMBER, Character.OTHER_NUMBER, Character.NON_SPACING_MARK,
                Character.COMBINING_SPACING_MARK, Character.ENCLOSING_MARK -> true;
            default -> false;
        };
    }

    private static boolean eastAsian(int scalar) {
        return (scalar >= 0x3040 && scalar <= 0x30ff) ||
            (scalar >= 0x3400 && scalar <= 0x9fff) ||
            (scalar >= 0x20000 && scalar <= 0x3134f);
    }

    static Map<Integer, Integer> featureCounts(String text, int buckets) {
        if (text == null || text.codePointCount(0, text.length()) > LABEL_LIMIT) {
            return Map.of();
        }
        String normalized = normalize(text);
        if (normalized.isEmpty()) {
            return Map.of();
        }

        Set<String> keys = new HashSet<>();
        String previous = null;
        for (String word : normalized.split(" ")) {
            keys.add("w:" + word);
            if (previous != null) {
                keys.add("p:" + previous + " " + word);
            }
            previous = word;
            int[] wrapped = ("^" + word + "$").codePoints().toArray();
            for (int size = 2; size <= 4; size++) {
                for (int i = 0; i + size <= wrapped.length; i++) {
                    keys.add("c:" + new String(wrapped, i, size));
                }
            }
        }

        Map<Integer, Integer> counts = new HashMap<>();
        for (String key : keys) {
            int hash = Blake2s32.digest(key.getBytes(StandardCharsets.UTF_8));
            counts.merge(hash & (buckets - 1), hash < 0 ? 1 : -1, Integer::sum);
        }
        return counts;
    }
}
