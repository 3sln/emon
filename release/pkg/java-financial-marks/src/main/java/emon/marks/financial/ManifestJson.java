package emon.marks.financial;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Strict JSON reader for pack manifests and Model projections. */
final class ManifestJson {
    private static final Pattern NUMBER = Pattern.compile("-?(?:0|[1-9][0-9]*)(?:\\.[0-9]+)?(?:[eE][+-]?[0-9]+)?");
    private final String input;
    private final int maxDepth;
    private int at;

    private ManifestJson(String input, int maxDepth) {
        this.input = input;
        this.maxDepth = maxDepth;
    }

    static Object read(String input) {
        return read(input, 64);
    }

    static Object read(String input, int maxDepth) {
        ManifestJson parser = new ManifestJson(input, maxDepth);
        Object first = parser.value(0);
        parser.whitespace();
        if (parser.at != input.length()) {
            throw parser.invalid();
        }
        return first;
    }

    private Object value(int depth) {
        whitespace();
        if (depth > maxDepth || at >= input.length()) {
            throw invalid();
        }
        return switch (input.charAt(at)) {
            case '"' -> string();
            case '{' -> object(depth + 1);
            case '[' -> array(depth + 1);
            case 't' -> literal("true", true);
            case 'f' -> literal("false", false);
            case 'n' -> literal("null", null);
            default -> number();
        };
    }

    private Map<String, Object> object(int depth) {
        ++at;
        Map<String, Object> out = new LinkedHashMap<>();
        if (take('}')) {
            return out;
        }
        do {
            whitespace();
            String key = string();
            if (out.containsKey(key) || !take(':')) {
                throw invalid();
            }
            out.put(key, value(depth));
        } while (take(','));
        if (!take('}')) {
            throw invalid();
        }
        return out;
    }

    private List<Object> array(int depth) {
        ++at;
        List<Object> out = new ArrayList<>();
        if (take(']')) {
            return out;
        }
        do {
            out.add(value(depth));
        } while (take(','));
        if (!take(']')) {
            throw invalid();
        }
        return out;
    }

    private String string() {
        if (at >= input.length() || input.charAt(at++) != '"') {
            throw invalid();
        }
        StringBuilder result = new StringBuilder();
        while (at < input.length()) {
            char character = input.charAt(at++);
            if (character == '"') {
                return result.toString();
            }
            if (character < ' ') {
                throw invalid();
            }
            if (character == '\\') {
                if (at >= input.length()) {
                    throw invalid();
                }
                character = switch (input.charAt(at++)) {
                    case '"', '/', '\\' -> input.charAt(at - 1);
                    case 'b' -> '\b';
                    case 'f' -> '\f';
                    case 'n' -> '\n';
                    case 'r' -> '\r';
                    case 't' -> '\t';
                    case 'u' -> hexScalar();
                    default -> throw invalid();
                };
            }
            result.append(character);
        }
        throw invalid();
    }

    private char hexScalar() {
        if (input.length() - at < 4) {
            throw invalid();
        }
        int codeUnit = 0;
        for (int i = 0; i < 4; ++i) {
            char character = input.charAt(at++);
            int digit = character < 128 ? Character.digit(character, 16) : -1;
            if (digit < 0) {
                throw invalid();
            }
            codeUnit = codeUnit * 16 + digit;
        }
        return (char) codeUnit;
    }

    private Object literal(String text, Object value) {
        if (!input.startsWith(text, at)) {
            throw invalid();
        }
        at += text.length();
        return value;
    }

    private double number() {
        Matcher match = NUMBER.matcher(input).region(at, input.length());
        if (!match.lookingAt()) {
            throw invalid();
        }
        at = match.end();
        return Double.parseDouble(match.group());
    }

    private boolean take(char match) {
        whitespace();
        if (at < input.length() && input.charAt(at) == match) {
            ++at;
            return true;
        }
        return false;
    }

    private void whitespace() {
        while (at < input.length() && " \n\r\t".indexOf(input.charAt(at)) >= 0) {
            ++at;
        }
    }

    private IllegalArgumentException invalid() {
        return new IllegalArgumentException("invalid JSON at character " + at);
    }
}
