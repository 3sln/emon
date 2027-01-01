"""Compose UTF-8 label shards without training data, dependencies or downloads."""
import argparse
import json
from pathlib import Path
import re

SOURCE = Path(__file__).resolve().parents[1] / "lexicons/financial.tsv"
SOURCES = (SOURCE, SOURCE.with_name("document.tsv"), SOURCE.with_name("identity.tsv"))
CONTEXTS = ["generic", "receipt", "statement", "identity", "document"]
ROLES = ("total subtotal tax cash change tip discount item_count date time "
         "amount_due balance credit debit "
         "account_number person_name address email phone government_id birth_date card_number "
         "ssn curp tax_id passport_number first_name last_name postal_code city state_region country "
         "organization customer_id document_number reference_number period_start period_end due_date "
         "issue_date bank_name branch_name branch_code routing_number account_type currency interest_rate "
         "invoice_number order_number transaction_id employee_id ifsc_code micr_code period rounding service_charge total_modifier settlement_modifier bank_marker "
         "card_payment electronic_payment receipt_title address_marker contact_marker merchant_marker month_name opening_balance closing_balance payment minimum_due net_pay gross_pay deductions_total credits_total debits_total current_charges").split()
# Codes 77 through 85 are structural roles reserved by emon.semantic.
ROLE_CODES = {name: i for i, name in enumerate(ROLES, 1)}
ROLE_CODES["failed_marker"] = 86
ROLE_CODES["authorization_marker"] = 87
ROLE_CODES["card_entry_marker"] = 88
ROLE_CODES["account_suffix"] = 91  # D1286
PACKS = {"receipts": {0, 1, 4}, "statements": {0, 2, 4}, "invoices": {0, 4},
         "finance": {0, 1, 2, 4}, "identity": {3}, "document": {4}, "everything": {0, 1, 2, 3, 4}}


def canonical(tag):
    tag = tag.replace("_", "-")
    if not re.fullmatch("[a-zA-Z]{2}(-[a-zA-Z]{2})?", tag):
        raise ValueError(f"Expected language or language-region, got {tag!r}")
    lang = tag[:2].lower()
    return ("nb" if lang == "no" else lang) + tag[2:].upper()


def records(source):
    for line_no, line in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        try:
            locale, context, role, term = line.split("\t")
            tag = canonical(locale)
            if not term.strip() or len(term) > 128 or any(ord(c) < 32 for c in term):
                raise ValueError("expected a label of 1 to 128 characters")
            scope = CONTEXTS.index(context)
            kind = ROLE_CODES[role]
        except (KeyError, ValueError) as exc:
            raise ValueError(f"{source}:{line_no} {exc}") from exc
        code = tag.replace("-", "") if "-" in tag else tag + "--"
        yield tag, scope, f"{kind:02}{scope}{code}\t{term}\n"


def compose(packs, locales, source=SOURCE, shards=()):
    scopes = set().union(*(PACKS[p] for p in packs))
    wanted = {canonical(tag) for tag in locales}
    languages = {tag[:2] for tag in wanted}
    included = set()
    lines = set()
    sources = [(path, scopes) for path in (SOURCES if source == SOURCE else [source])] if packs else []
    sources.extend((shard, None) for shard in shards)
    for path, allowed in sources:
        for tag, scope, line in records(path):
            if allowed is not None and scope not in allowed:
                continue
            if wanted and tag not in wanted and tag not in languages:
                continue
            included.add(tag[:2])
            lines.add(line)
    if languages - included:
        raise ValueError(f"No vocabulary for {sorted(languages - included)}")
    return "".join(sorted(lines))


def builtin_groups(source=SOURCE):
    groups = {}
    for tag, scope, line in (record for path in (SOURCES if source == SOURCE else [source]) for record in records(path)):
        name = tag.upper().replace("-", "_")
        groups.setdefault(name, {}).setdefault(scope, set()).add(line)
    return groups


def js_library():
    """Stage independent ES modules so selecting a shard loads only that shard."""
    modules = {}
    imports = []
    refs = []
    for name, group in sorted(builtin_groups().items()):
        for i in sorted(group):
            key = f"{name.lower()}/{CONTEXTS[i]}"
            data = json.dumps("".join(sorted(group[i])), ensure_ascii=False)
            modules[key + ".js"] = f"export const SHARD = {data};\n"
            modules[key + ".d.ts"] = "export declare const SHARD: string;\n"
            ref = key.replace("/", "_")
            imports.append(f"import {{ SHARD as {ref} }} from './{key}.js';")
            refs.append(ref)
    modules["everything.js"] = "\n".join(imports + [
        "export const EVERYTHING = Object.freeze([", *[f"  {ref}," for ref in refs], "]);", ""])
    modules["everything.d.ts"] = "export declare const EVERYTHING: readonly string[];\n"
    return modules


def rust_library(source=SOURCE):
    groups = builtin_groups(source)
    lines = ["//! Generated from lexicons/*.tsv built-ins by tools/compose_lexicon.py --rust.",
             "//! Import individual shards or pass a composition to Dictionary::from_shards."]
    for name, group in sorted(groups.items()):
        lang = name.lower()
        lines.append(f"pub mod {lang} {{")
        for i in sorted(group):
            data = json.dumps("".join(sorted(group[i])), ensure_ascii=False)
            lines.append(f"    pub mod {CONTEXTS[i]} {{")
            lines.append(f"        pub const SHARD: &str = {data};")
            lines.append("    }")
        for pack, scopes in PACKS.items():
            if pack == "everything":
                continue
            refs = []
            for part in dict.fromkeys([name[:2], name]):
                for i in sorted(scopes.intersection(groups[part])):
                    refs.append(f"super::{part.lower()}::{CONTEXTS[i]}::SHARD")
            if not refs:
                continue
            lines.append(f"    pub const {pack.upper()}: &[&str] = &[{', '.join(refs)}];")
        lines.append("}")
    for pack, scopes in PACKS.items():
        lines.append(f"pub const {pack.upper()}: &[&str] = &[")
        for name, group in sorted(groups.items()):
            for i in sorted(scopes.intersection(group)):
                lines.append(f"    {name.lower()}::{CONTEXTS[i]}::SHARD,")
        lines.append("];")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pack", choices=sorted(PACKS), action="append", default=[])
    parser.add_argument("--locale", action="append", default=[])
    parser.add_argument("--shard", action="append", type=Path, default=[])
    parser.add_argument("--rust", action="store_true", help="regenerate the built-in Rust library")
    parser.add_argument("--js", action="store_true", help="print npm module paths and sources as JSON")
    parser.add_argument("-o", "--out", type=Path)
    args = parser.parse_args()
    if args.js:
        if args.out or args.rust or args.pack or args.shard or args.locale:
            parser.error("--js generates the complete built-in library on stdout")
        print(json.dumps(js_library()))
        raise SystemExit
    if not args.out:
        parser.error("--out is required")
    if args.rust:
        if args.pack or args.shard or args.locale:
            parser.error("--rust generates the complete built-in library")
        result = rust_library()
    else:
        if not args.pack and not args.shard:
            parser.error("provide at least one --pack or --shard")
        result = compose(args.pack, args.locale, shards=args.shard)
    args.out.write_bytes(result.encode())
