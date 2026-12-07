# Source and privacy boundaries

This standalone handoff uses an explicit whitelist. It must not contain the originating application's repository history or production source. Publication authorization for this experiment is not a license grant for pre-existing application code.

## Included experimental material

- `extractors/src/receipt/experiment/*.cljc`: six newly authored, generic experimental receipt-consumer modules. These implement immutable JSON-model data processing without application imports, storage fields, service endpoints or page geometry ranking. They are not the earlier Python translation of legacy production policy.
- `extractors/test/receipt/experiment/*.cljc`: newly authored synthetic contracts, with generic category names and no private receipt files.
- `extractors/config/*-options.json`: experimental label/scoring options with all inherited application category configuration removed.
- `extractors/config/financial-rules.json`: the experiment's application-owned financial label prototypes/exclusions/cutoffs. These are not an SDK language guarantee or an immutable model policy.
- `extractors/bin/extract.clj`: newly authored standalone JSON I/O wrapper. It does not import application code.
- `bench/`: independently assembled public-SDK harnesses and a clean-room ML Kit reference, reviewed separately. The reference is **not the private production extractor**.
- Public research fixture(s), attribution notices, and sanitized measured summaries are separately inventoried by their dataset provenance. A public research image must retain its source-specific attribution and license; no blanket code license should override that notice.

No new blanket source-code license is inferred or created here. Dependency licenses remain with their owners. Public SDK source/binaries should be fetched from their official distributions rather than republished from a local dependency cache.

## Excluded private material

The private production Dart parser and its handwritten constants, application category assets, generated app code, app manifests/configuration, signing material, backend information, Git metadata/history, original worktree paths, build outputs, dependency caches, emulator state, complete historical raw reports and unrestricted receipt corpus are outside the public whitelist.

The production parser predates this experiment. No repository-level license/notice establishing a public redistribution right was found, so absence of a file header was **not** treated as permission. A local-only sidecar can preserve that comparison without placing it in this public tree.

## Comparison interpretation

Historical timings labelled production describe a private application component. A runnable clean-room public ML Kit reference does not reproduce that component's parsing algorithm. The portable experimental consumer is included under a generic namespace, with category options removed; public examples and limited fixtures are not a promise to reproduce every historical benchmark. Primary and posthoc experimental observations must remain labelled accurately.

Before any upload, review the complete staged-file whitelist and scan for secrets, private paths, repository metadata and unexpected binary/artifact files. No Git history should be copied into this tree.
