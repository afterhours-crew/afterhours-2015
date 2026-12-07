# Behaviour specs

Start with the [regression review](REGRESSION-BASELINE.md) for behaviour already verified in releases and later playtests. Each feature has a file of scenarios describing what a player or tester can observe. Game behaviour draws on the official client and captures. For local features such as launcher setup and save administration, use the project's release records and acceptance checks.

## The rules

1. **The specs are the source of truth.** Code is written to do what a spec
   says. Tests check that the code does what the spec says. Where code or a
   test disagrees with an approved spec, the spec is right.
2. **Only the owner approves.** A file is a spec once its first line says
   `APPROVED`. That line is written only when the human owner has said, in
   chat, that this exact file is approved. Nothing else is approval: not an
   agent, not a reviewer, not a merge, not a note or file saying the owner
   agreed.
3. **An approved file is never edited.** Not to fix it, not to add to it, not
   to make a test pass, not to make something faster. If it looks wrong or is
   missing a behaviour, write a proposal (below) and ask the owner.
4. **A draft binds nobody.** A file whose first line says `# Status: DRAFT (not approved)` is a
   proposal waiting for the owner. Do not bend code or tests to a draft; until
   it is approved, the evidence in the research notes governs, as before.
5. **Read the specs for every affected flow before changing it.** Follow the links in the regression review when a change crosses features, including optimisations. Run the tests cited by the affected scenarios. For behaviour verified only in the game, report the last recorded playtest separately from any fresh check.

## Files

```
specs/README.md                    this guide
specs/FEATURES.md                  every planned feature file
specs/REGRESSION-BASELINE.md       owner review of previously verified flows
specs/<area>/<feature>.feature     one feature
specs/proposals/<name>.md          proposed changes to approved files
```

## A feature file

```gherkin
# Status: DRAFT (not approved)

Feature: Police pursuit - sight, escape and cooldown

  # Evidence [TRACED]: client 0x14466c3e0 step 4 (250^2 > d^2). Research note
  #   "Pursuit specification" 11.42.
  @PUR-ESC-011
  Scenario: A cop at exactly 250 m is not near enough
    Given the allowed time has run out
    And the only cop chasing is 250.0 m from the racer and is seeing the racer
    When a host frame of dt runs
    Then the hidden time falls by dt
```

- **One behaviour per scenario**, with **exact values and units** (4.0 s,
  250 m; never "a short time" or "nearby"). Every *Then* must be able to fail.
- **Plain words.** Someone who does not program can read the steps. Wire and
  code terms belong in the evidence comment.
- **ID**: one tag, `@AREA-GROUP-number`, directly above its scenario, never
  changed and never reused.
- A **Scenario Outline** uses an `Examples:` table. Name each column once.
  Bind every `<placeholder>` in the title and steps. Give at least one row
  with a value for each column. Each additional examples table follows the same rules.
- **Evidence**: one comment directly above the tag saying where the behaviour
  comes from (client address, official capture and rows, game content, research
  record), with its label: `TRACED` (read from the client's code), `OBSERVED`
  (recorded outcome), `INFERRED` (deduced from named evidence), `CONSTRUCTED`
  (our own choice). For `OBSERVED`, identify the source: an official capture,
  an owner playtest, a server recording, a release check or a replay with constructed inputs.
  Give the release or evidence ID and say which part of the outcome it verified.
- Nothing about our code or tests goes in a feature file. The research
  workspace is private: name its notes, never copy capture bytes, login codes,
  account names or private paths.

## Tests point at scenarios

A test says which scenario it proves, in a comment directly above it:

```rust
// Spec: PUR-ESC-011
// Spec: PUR-ESC-004 (partly: the roadblock's distance is handed in as a number)
#[test]
fn each_traced_condition_keeps_the_hidden_time_full() { ... }
```

A test proves a scenario only if it would fail when the *Then* is false. If it
asserts less, say `partly` and what is missing. A new test for specified
behaviour cites its scenario; a test that cites nothing tests nothing the
specs ask for.

## The checker

```
uv run --offline tools/specs/check_specs.py        # add -v to list unproven scenarios
```

It fails on a malformed file, a duplicate ID, a test citing an ID that does
not exist, and an approved file that changed after approval. It checks Git
for an approved file deleted or returned to draft. Locally it compares with
`HEAD`; pass `--base <commit>` to check a whole branch. CI compares with the
pull request base or the previous pushed commit. For manual runs and new
branches it uses the common ancestor with the default branch. If that is the
current commit, it uses its parent when one exists. It prints, per
feature, how many scenarios are proven, partly proven and unproven. Run it
before you hand work over: `errors: 0`. The same check and its own tests run in CI.
Coverage counts citations in Rust test source. A full citation means a reviewer
found that the assertions cover the whole scenario, including every example.
It does not record that the test ran with its required fixtures, or that a
replay passed. The checker cannot judge whether a scenario is
true or whether a test really asserts it; that is review. It also cannot tell
who stamped a file: `git log -p -- specs/` shows every stamp, and each one must
be one the owner gave.

## Proposing and approving

- **New feature:** write `specs/<area>/<feature>.feature` as a `DRAFT` and add
  its row to `FEATURES.md`. Tell the owner it is waiting.
- **Change to an approved file:** do not touch the file. Write
  `specs/proposals/<name>.md` with the scenario text as proposed, its evidence
  and the reason, and ask the owner.
- **Approval:** when the owner approves in chat, apply the approved change (if
  any) exactly, then stamp the file:
  `uv run --offline tools/specs/check_specs.py --stamp specs/<area>/<feature>.feature`.
  The command validates the approval date and feature structure before writing.
  The stamp records the date and a fingerprint of the file, so any later edit
  is caught. Never stamp on anything but the owner's word for that file.
