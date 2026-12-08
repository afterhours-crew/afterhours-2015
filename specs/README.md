# Behaviour specs

Start with the [regression review](REGRESSION-BASELINE.md) for behaviour already verified in releases and later playtests. Each feature has a file of scenarios describing what a player or tester can observe. Game behaviour draws on the official client and captures. For local features such as launcher setup and save administration, use the project's release records and acceptance checks.

## Read and approve locally

From the server checkout, run `uv run --offline tools/specs/review.py` and open the local address it prints. The reviewer starts with the regression review order. Select a file to read its scenarios and evidence, or jump to a scenario by title. **Skip for now** leaves the file in draft. **Approve this file** stamps the displayed version and moves to the next draft. If the file changed on disk, read the updated version before approving it. The stamp is saved in the `.feature` file and can be committed with the usual Git workflow.

Open a scenario’s sources to inspect the implementation, the test that exercises it and its historical evidence. The full file view includes the original comments and the exact text submitted for approval.

To review a particular batch, pass the files in the order you want to read them.

```sh
uv run --offline tools/specs/review.py \
  specs/garage/buying-selecting-selling-cars.feature \
  specs/garage/warehouse.feature
```

For a saved list, run `uv run --offline tools/specs/review.py --file-list my-review.txt`. Put one `.feature` path on each line, relative to the list's directory. Blank lines and lines beginning with `#` are ignored. Each file appears once in its original order. Use `--port 8766` to open a second queue alongside the first one.

## The rules

1. **The specs are the source of truth.** Code is written to do what a spec
   says. Tests check that the code does what the spec says. Where code or a
   test disagrees with an approved spec, the spec is right.
2. **Only the owner approves.** The owner can approve the exact file in chat or personally click **Approve this file** on its displayed version in the local reviewer. Its first line then records `APPROVED`, the date and the fingerprint. Agents may demonstrate approval on disposable fixtures only.
3. **An approved file stays fixed until the owner approves an exact amendment.**
   If a rule looks wrong or misses a behaviour, write a proposal for the owner
   before editing the approved file. See [proposing and approving](#proposing-and-approving).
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

Feature: Buying garage parts

  # Evidence [OBSERVED]: The v0.3.0 Garage Upgrades guide records the purchase rule.
  # E882 records a fuel-pump purchase during a network interruption.
  @GAR-PRT-006
  Scenario: Retrying the same part purchase gives the player one part for one payment
    Given the player owns a car and can afford a compatible part on offer
    When the server receives the purchase and the game retries that same purchase
    Then the player owns one new instance of the selected part for that car
    And the player's balance falls by the listed price once
    And the car's fitted equipment stays the same until the player equips the part
```

- State the rule the game or local feature is intended to follow. Use exact values and units for defined thresholds, prices fixed by a contract, and other quantities that are part of the rule. Use the listed price when each offer sets its own price. Put the particular car, test balance or interruption duration in the evidence or an example unless the rule depends on it. Check the intended scope against game data, traced behaviour, the release contract or an owner decision. Keep unresolved design questions open.
- Write one behaviour per scenario. Every *Then* must be able to fail.
- **Plain words.** Name who acts, what they do and which result the player, game or operator receives. For ordering rules, give the order. Include technical terms when the rule concerns that interface and its reader needs them.
- **ID**: one tag, `@AREA-GROUP-number`, directly above its scenario, never
  changed and never reused.
- A **Scenario Outline** uses an `Examples:` table. Name each column once.
  Bind every `<placeholder>` in the title and steps. Give at least one row
  with a value for each column. Each additional examples table follows the same rules.
- **Evidence**: one comment directly above the tag saying where the behaviour
  comes from (client address, official capture and rows, game content, research
  record), with its label: `TRACED` (read from the client's code), `OBSERVED`
  (recorded outcome), `INFERRED` (deduced from named evidence), `CONSTRUCTED`
  (a project-defined rule or a constructed fixture, with its source identified). For `OBSERVED`, identify the source: an official capture,
  an owner playtest, a server recording, a release check or a replay with constructed inputs.
  Give the release or evidence ID and say which part of the outcome it verified. For a numbered passage, link the named document at the cited release. Use [scenario sources](evidence/scenario-sources.md) to link local production and test files by function name. The reviewer resolves those functions in the current checkout.
- Keep fixture and implementation details in the evidence comments. The research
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

A test proves a scenario only if it would fail when the *Then* is false. If it asserts less, say `partly` and name the missing outcome. Keep the unit tests for individual calculations, parsing, error paths and boundaries. Run the existing unit and integration suites independently of the executable specs.

## Run the scenarios

```sh
uv run --offline tools/specs/run_specs.py --id GAR-PRT-006
uv run --offline tools/specs/run_specs.py specs/garage/buying-parts.feature
uv run --offline tools/specs/run_specs.py --file-list my-review.txt
```

With no selection, the runner includes every feature outside `specs/police/`, including drafts. Within `specs/police/`, it includes approved files and files linked from the [regression review](REGRESSION-BASELINE.md). To run a police draft outside that queue, pass its file or scenario ID.

The default `--check-bindings` audit requires a regression-review link for every file selected by default. When adding a draft to that review, label it as awaiting owner approval. Running the scenario and approving its wording are separate actions.

Every selected ID must pass. An unexpected result, missing test, missing adapter or failed secondary assertion returns a failing exit status. Public CI also runs `--portable` and the independent Cargo unit and integration suites.

Every selection checks that scenario IDs are unique across the checkout. Executable features support tagged `Scenario` and `Scenario Outline` sections, `Given`/`When`/`Then` steps, `And`/`But`, and outline `Examples` tables. Put each prerequisite in its scenario. `Background`, `Rule`, steps outside a scenario, step data tables and doc strings produce an execution error, including with `--check-bindings` and `--portable`. The structural checker and reviewer can still open historical police drafts that use shared setup.

Rust bindings named `executes_<id>` read the checked-in steps through `tools/specs/steps.rs`. Bind operations individually or bind a whole single-case integration test that checks every ordered step. Keep the existing unit tests independently runnable. An outline must exercise every example. A secondary Rust check named `also_<id>` must pass whenever the main binding runs.

For a worked example, follow `GAR-PRT-006` from the [purchase scenario](garage/buying-parts.feature) to [its Rust binding](../crates/services/src/purchase/tests.rs). The binding submits the purchase twice and checks the saved part and balance.

The complete local run can use the installed data (`AFTERHOURS_GAME_DIR` and `AFTERHOURS_SPEC_CONTENT`), a headless server-replay executable (`--replay-adapter`) and a desktop release test executable (`--desktop-adapter`). The adapters receive the selected feature's expanded steps on standard input and return one result per ID. The private lane kit's `specs.sh LANE` configures all three from the local project. No game session is required. Keep historical playtest observations in the evidence notes. An incomplete binding reports `PARTIAL` and fails the run.

## The checker

```
uv run --offline tools/specs/check_specs.py        # add -v to list partial and missing citations
```

It fails on a malformed file, a duplicate ID, a test citing an ID that does
not exist, and an approved file that changed after approval. It checks Git
for an approved file deleted or returned to draft. Locally it compares with
`HEAD`; pass `--base <commit>` to check a whole branch. CI compares with the
pull request base or the previous pushed commit. For manual runs and new
branches it uses the common ancestor with the default branch. If that is the
current commit, it uses its parent when one exists. It prints, per
feature, how many scenarios have a full citation, a partial citation or no citation. Run it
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
- **Approval:** the local reviewer's button stamps a draft directly. When the owner approves in chat, apply the approved change (if
  any) exactly, then stamp the file:
  `uv run --offline tools/specs/check_specs.py --stamp specs/<area>/<feature>.feature`.
  The command validates the approval date and feature structure before writing.
  The stamp records the date and a fingerprint of the file, so any later edit
  is caught. Never stamp on anything but the owner's word for that file.

For an amendment to an already approved file, the base comparison also checks the SHA-256 of the entire revised file (with LF line endings). After the owner accepts the exact proposal, the owner can allow the reported `specs/path.feature digest` pair in `APPROVED_SPEC_REVISIONS`. The local checker reads that variable. CI reads the repository variable of the same name, one exact revision per line. A new edit requires a new decision. Removing a protected file or returning it to draft still fails. First-time approval in the local reviewer requires no extra setup. GitHub routes changes to the specs and their tooling to the owner via `.github/CODEOWNERS`. Requiring that review before merging depends on the repository's branch protection settings.
