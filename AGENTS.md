# Project instructions

Read README.md and CONTRIBUTING.md, then inspect git status before making changes.
Before you touch a feature, read its spec under `specs/` (see the next section).
Preserve existing work. This repository is the canonical home of the server and
all first-party runtime dependencies. Promote settled, tested components
incrementally; do not wait for a complete working server.

## Specs are the source of truth (decision of 2026-12-07)

`specs/` holds the behaviour specs: one Given/When/Then file per feature, for
every feature of the server. They cover official game behaviour and the local features
verified in Afterhours releases. [specs/README.md](specs/README.md) is the guide.

- Use [the regression review](specs/REGRESSION-BASELINE.md) to find existing flows a change could affect. Read their specs before editing, including for performance work. Run the cited checks and identify any player-visible outcome that still depends on a playtest.
- Specify the underlying rule and observable outcome. Keep the details of an individual run in its evidence or examples. A player report alone does not establish a general requirement. Record unresolved intent for owner review.
- Treat ordinary gameplay, including story missions and pursuits, as playable by one driver. Other lobby players may interfere. Require another player only for a feature explicitly defined as multiplayer.
- Bind the scenario steps to the production code and assert each expected outcome. Keep running the unit and integration suites independently. Report missing bindings, required fixtures and outstanding in-game checks.
- Write code to do what the spec says. Write tests to check that the code does
  what the spec says, and cite the scenario above each test (`// Spec: ID`).
  Where code or a test disagrees with an approved spec, the spec is right.
- The human owner can approve the displayed draft directly in the local spec reviewer.
  Only the owner may operate its approval button on project specs. An agent needs
  the owner's explicit instruction in chat to stamp a file or edit an approved spec.
- Never change a spec to make a test pass, to make something faster, or
  because the code does something else.
- If a spec looks wrong or misses a behaviour, write the change as a proposal
  (`specs/proposals/`, or a new `DRAFT` file for a new feature) with its
  evidence, and ask the owner. A draft binds nobody until it is approved.
- Run the structural checker (`tools/specs/check_specs.py`) and binding audit (`tools/specs/run_specs.py --check-bindings`) before handoff. Run affected scenarios through `run_specs.py --id ID` or the local lane kit, then run the independent Cargo suite. Record the actual results. The private lane kit runs the independent suite and the full local scenario run together with `gates.sh LANE qualify`. Only the owner can authorize an exact change to a previously approved rule.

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
