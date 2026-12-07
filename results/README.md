# Recorded observations, not new benchmark claims

`historical.json` contains a small whitelisted summary of previous measurements. No raw OCR, full native model JSON, application source, machine paths, process IDs or account records are included.

All timing repetitions use **one independently sourced receipt**. They do not represent multiple receipts or a population benchmark. All observations were made on a shared debug Android emulator; physical-device and controlled release-build performance remain unmeasured.

| Historical condition | Time |
| --- | ---: |
| Emon .9 source JPEG 3000×4000, one public-API profile |125.666s |
| Emon .9 app JPEG 1000×1333, initial |18.564s |
| Emon .9 app JPEG, three warm conversions |15.383/16.368/17.957s |
| Emon .9 app JPEG, warm median |16.368s |
| Private application extractor, same app JPEG, initial |9.644s |
| Private application extractor, three warm calls |8.161/10.495/9.128s |
| Private application extractor, warm median |9.128s |
| Private application same-pass OCR, warm median |8.297s |

The historical private application extractor is **not redistributed**. The runnable clean-room MLKit reference is different code and must produce its own measurements; it must not inherit the private extractor's timings or accuracy label.

An optimized SDK has **not** been implemented or measured in these results. The maintainer can supply a separately identified version/build to the same harness. Keep its outputs distinct from the current .9 baseline.

## Timing definitions

- **Emon convert:** public conversion only. Explicit Google model installation/readiness, opening/setup, JSON serialization, cleanup, financial marking and receipt-field selection are outside this timer.
- **Private application extraction:** file decode, one recognition pass and private receipt-field selection. Its same-pass recognition duration was captured separately.
- **OCR callback union:** merged adapter callback wall intervals. Includes bridge/bitmap handling/readiness/MLKit, not pure learned-model CPU time.
- **Outside callback wall:** convert duration minus the callback union. This is not automatically pure layout/native CPU time.
- **Compression:** an earlier common acquisition step, recorded separately; both app-resolution pipelines consume identical already compressed bytes.

Google model installation was awaited before the timed app-resolution conversions; no download events were recorded during their four passes. The source and compressed profiles were not randomized and were run in different sessions. Provider configuration also differs: the historical application used the official bundled Latin 16.0.1 package, while Emon .9 default used Play services Latin 19.0.1. These dependency labels do not establish the identity or relative speed of Google's learned OCR weights. The bundled artifact legitimately has GMS 19 as a transitive dependency; a flat dependency list alone does not identify model delivery.

The raw profile made 29 callbacks; the app-resolution profile made seven. Raw callback union was 72.431 s, with 53.235 s outside callbacks. App-resolution warm callback union median was 7.384 s, with 8.984 s outside. The sanitized callback files retain numerical dimensions/regions/times only. Their cumulative PNG byte counts are API payload, not network download volume or installed model storage.

Expected total is 1.99. In the historical app-resolution check, the private extractor emitted 9; the experimental tags/text modes abstained, while hybrid emitted 199. None recovered the correct total. The four Emon timing passes produced byte-identical native JSON, so quality was checked on one unique model, not four independent receipt samples. This result must not be described as an optimized SDK or clean-room reference result.

The original performance investigation and follow-up are public at [emon issue 48](https://github.com/3sln/emon/issues/48) and [the app-resolution follow-up](https://github.com/3sln/emon/issues/48#issuecomment-7495061146). New harness outputs should record fixture hash, SDK build/version, provider, model readiness, environment and every individual sample before calculating a summary.
