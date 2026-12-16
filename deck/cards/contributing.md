---
title: Contributing
summary: The kin-first rule, the tools you need, the tasks and gates, and the decision log.
tags: [contributing, development]
slug: contributing
---

# Contributing

emon is unusual in one way that decides how you work on it: **the logic is written once, in [kin](https://github.com/3sln/kin), and generated into Rust, Go, Java and C#.** The generated code is committed (`gen/`), the hosts around it are small and hand-written (`host/`), and the same inputs must give the same bytes on every host. [SPEC.md](https://github.com/3sln/emon/blob/main/SPEC.md) says what emon is; [DEVLOG.md](https://github.com/3sln/emon/blob/main/DEVLOG.md) says what is built, in what order, and why.

The full guide is [CONTRIBUTING.md](https://github.com/3sln/emon/blob/main/CONTRIBUTING.md). In short:

## The kin-first rule

- A fix to what emon *reads or says* (a wrong table, a heading level, a reading order) is a change to a `.kin` file. Run `bb emit` and commit the regenerated `gen/` in the same commit; `bb drift` fails when `gen/` is stale.
- A change to a *port* or to a host's API is hand-written and must keep the hosts alike: `bb hosts` and `bb embedders` check the shape.
- kin is pinned by SHA in `deps.edn` and fetched on demand. A problem in kin is written up in the DEVLOG and fixed in kin's repository.

## What you need

`bb` (babashka), `clojure`, `sh` and `git`; `python3` for a few reference checks. Each host's toolchain (Rust, Go 1.21+, JDK 22+, a .NET SDK, Node 22+, a C compiler) is used when present and skipped, loudly, when not (`EMON_SKIP_JAVA=1` and friends skip one on purpose). A clean clone builds with `bb` and `git` alone. The 12 GB sample corpus is not in git and the gates do not need it.

## Tasks and gates

| Task | What it does |
|---|---|
| `bb check` | generate, compile and run every target |
| `bb emit`, `bb drift` | write `gen/`; check it matches the sources |
| `bb unit [go\|rust\|java\|csharp]` | the laws, as native tests on every target |
| `bb identity`, `bb repeat` | same bytes on every host, in memory and from an asynchronous source |
| `bb accuracy` | the scoreboard ratchet; it only moves up |
| `bb api-diff` | the public API matches `api/surface.edn` |
| `bb docs` | regenerate the generated parts of the docs |
| `bb package [--check]` | build every registry artifact; `--check` installs each into a clean project and runs the quickstarts |
| `bb ci core` | the fast core every pull request runs |

A pull request runs the fast core plus the gates its paths call for, from `ci/gate-map.edn`. Every tracked path must map to an entry; `bb ci plan --base origin/main` shows the plan.

## The decision log

[DEVLOG.md](https://github.com/3sln/emon/blob/main/DEVLOG.md) is append-only. Work is an item of a phase (`P11.6`) with a status key. A decision gets the next `D###` with **Decision**, **Why**, **Alternatives** and a sign-off line for the maintainer. Never renumber or edit another decision; a change of mind is a new decision that cites the old one.

## API and docs

From 0.1.0 the public entries of `api/surface.edn` are the API; a deliberate change is `bb api-diff --write` in the same commit. Every code block in `README.md` and `docs/` is a snippet that `bb package --check` compiles and runs, or is marked unverified.

## Licence

emon is MIT. By contributing you license your work under it. A new dependency needs an entry in `release/third-party.edn` with an allowed licence; jbig2dec and GPL-family components are never allowed.
