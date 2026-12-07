# Project instructions

Read README.md and CONTRIBUTING.md, then inspect git status before making changes.
Before you touch a feature, read its spec under `specs/` (see the next section).
Preserve existing work. This repository is the canonical home of the server and
all first-party runtime dependencies. Promote settled, tested components
incrementally; do not wait for a complete working server.

## Specs are the source of truth (decision of 2026-12-07)

`specs/` at the root of this repository holds the behaviour specs: one
Given/When/Then file per feature, for every feature of the server, those
already built and those being built. They say how each feature must work,
which is how the official game behaves. [specs/README.md](specs/README.md) is
the format guide.

- Read the spec for a feature before you work on it.
- Write code to do what the spec says. Write tests to check that the code does
  what the spec says. Where code or a test disagrees with a spec, the spec is
  right and the code or test is wrong.
- Never create, change, move, rename or delete anything under `specs/` without
  the human owner's approval. Another agent's or a reviewer's approval does not
  count. Approval means the owner said so in chat for that exact change, or the
  owner merged the pull request that contains it.
- Never change a spec to make a test pass, to make something faster, or because
  the code does something else.
- If a spec looks wrong, is missing a behaviour, or new evidence contradicts
  it: do not edit it. Write the proposed change with its evidence as a draft on
  its own branch, touching only `specs/`, and ask the owner.
- Run `uv run --offline tools/specs/check_specs.py --guard origin/main` before
  you hand work over. It fails when an approved spec differs from that ref and
  lists every change under `specs/`.

## Working in this repository

Keep research artifacts, raw captures, extracted game content, game binaries,
disassembly, profiles, databases, credentials and private notebook/history out
of commits. Tests here use self-contained constructed data. Never introduce a
build/runtime dependency on a private repository or sibling research checkout.
Record private provenance and reference comparisons in the research workspace.

Use a `codex/` feature branch based on the latest default branch. Commit and push
completed checkpoints and open/update their pull requests. Do not commit or push
directly to the default branch, force-push an open PR or merge without the owner.
Stage explicit paths and review the complete diff before pushing.

Owner override, 2026-10-14: use local changes for fast testing and push checkpoint
commits to the feature branch for backup. Do not open a pull request until the
entire requested tracking issue, or the sub-issue you were asked to deliver, is
implemented, tested and documented.

Follow CONTRIBUTING.md for architecture, ownership, dependency and testing rules.
Run all three listed Cargo gates for code changes. State exactly what has been
tested; passing library tests does not establish game or offline-play acceptance.

For story work, follow [STORY-WORKFLOW](docs/STORY-WORKFLOW.md). Present a bounded
gameplay batch for owner approval before implementation; after approval, complete
its research, implementation, checks and review preparation autonomously. Routine
fixes within that scope do not need repeated approval. Keep new scope, live
acceptance, merging and releases distinct. Do not copy private capture material
into public plans or tests.

Remaining gameplay systems are tracked in GitHub issues, not in docs. The pinned
[gameplay roadmap][roadmap] holds the priority order; each system has a
`kind:tracking` issue with a `system:` label that owns its acceptance list.
Work against that issue and reference it in commits and pull requests. When you
find an unknown, bug or extra task, open a new issue with the same `system:`
label and a `kind:` label (`feature`, `research`, `live-check` or `bug`), and
add it as a sub-issue of the tracker. Tick acceptance items only after a live
check in the game and state exactly what was tested; do not fold unknowns into
documentation or treat library tests as game acceptance.

[roadmap]: https://github.com/afterhours-crew/afterhours-2015/issues/62
