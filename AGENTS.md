# AGENTS.md

Working notes for AI agents in this repository. This file is about *how to work
here*, not about how to build UI with the framework — that is
[docs/AGENT-GUIDE.md](docs/AGENT-GUIDE.md).

## 0. Read before changing code

| Document | Why |
|---|---|
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | layers, frame pipeline, what is true today |
| [docs/DECISIONS.md](docs/DECISIONS.md) | ADRs; several revoke earlier decisions, read the retractions |
| [docs/VERSIONING.md](docs/VERSIONING.md) | SemVer contract and the release cycle |
| [docs/CI.md](docs/CI.md) | what each CI level actually proves, and what it does not |

Run the gates the way CI runs them, not by hand:

```bash
scripts/ci/verify-local.sh            # fmt, clippy, doc tests, tests, cross-compiles, deny
scripts/ci/verify-local.sh --display  # plus windowed smoke on this machine
```

The script exports CI's environment (`RUSTFLAGS=-D warnings`,
`GOST_REQUIRE_GPU=1`). Hand-rolled subsets have already cost this repository
several red CI runs: `cargo test --workspace --all-features` does **not** cover
the default-feature build that `cargo test --doc --workspace` compiles.

Versioning: every change gets a new version
(`scripts/version.sh bump prerelease "…"`). Do not tag unless asked — a tag
publishes a GitHub Release.

## 1. Structural hygiene

- Run [`deslop-please`](https://github.com/deterministic-machines/deslop-please)
  to check for sloppy code structure.
- Errors flagged by `deslop-please` must be fixed from first principles, don't
  do mechanical moves to hide them.
  - `module-cycle` & `tangle`: what is the intended layer of abstraction? Which
    module should be at which layer?
  - `field-leak` & `shallow-module`: Why we have these fields/functions at all?
    What are the patterns of use? Can they be hidden behind a narrow interface?
    Don't fix each leak one at a time, fix them holistically.
  - Draw a diagram to help user understand the before and proposed after
    structure.

Setup and invocation:

```bash
rustup component add rust-analyzer     # deslop-please drives rust-analyzer
cargo install deslop-please --locked
deslop-please                          # from the repository root
```

### Muting is not fixing

The tool ships an escape hatch (`--update-allow .deslop-please.allow`,
`--allow .deslop-please.allow`). Treat every entry in that file as a
*decision*, not as a way to make the run green:

- never add a suppression to satisfy the linter;
- a suppression needs the user's explicit approval for that exact finding, and
  a reason recorded next to it — the same rule this repository already applies
  to security advisories in `deny.toml`, where exactly one ignore exists and it
  names the ADR that tracks it;
- if the only way to silence a finding is to move code around until the linter
  stops looking, that is the mechanical move this section forbids: say so
  instead.

### Where the diagram goes

- in the commit message when the fix is contained;
- as an ADR in `docs/DECISIONS.md` when module boundaries or the layering
  change, because that is a decision the next reader must be able to find
  without reading the diff.

Before/after is the useful form: which module depended on which, and which edge
disappears. `deslop-please`'s own README has four worked examples
(`module-cycle`, `tangle`, `field-leak`, `shallow-module`) to copy the shape
from.

## 2. Claims need evidence

Repo-specific, learned the hard way:

- A green counter is not evidence until it has been shown to fail. Every gate
  added here (damage parity, the GPU corpus, the interior-pixel metric) was
  validated by mutating the code and watching it go red. If you cannot make it
  fail, it is not testing anything.
- Never loosen a gate to make a run pass, and never mark a red step
  `continue-on-error`. If a gate is wrong, fix the gate and say why in an ADR.
- When a measurement contradicts what a document says, the document is the
  thing to fix — in the same commit, in the same file that made the claim, with
  the retraction visible. Several ADRs here contain explicit
  "поправка"/"revoked" sections; that is the house style, not an accident.
- Say what was *not* verified. "Tests pass" means nothing about platforms the
  tests never ran on.
