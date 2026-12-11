# Two escape-state events at a pursuit's creation

Proposed for the owner's approval as an addition to the draft
`specs/police/pursuit-pull-over-and-activation.feature`. No `.feature` file is changed. Built by
decision d14 of round 33 (a rule from official rows with no counter-example, its receiver not
traced); this proposal records it, as the round 33 review asked.

## Evidence

OBSERVED: every pursuit game mode (asset 48/3399/0) in the decodes of chain `3f39bf73-56722cea`
(`ref-mro` = mro-easy, `ref-e1026`, `ref-e994-run-02`). Times are world times in seconds; a row is
the 0-based index in the decode's `rows`, host rows only; where two host rows share the time both
are named. The reader and its output are in the round's scratch (`r33/cops/modefires.py`,
`modefires-*.txt`; rows from `r33/cops-fix/rowidx.sh`, `*.rows`), never committed.

Exactly two `Fire { entity: 1, events: [3] }` on the mode after its creation and before any other
event on it, 11 of 11:

| Capture | Mode | Created | The two `[3]` | Row | Same row as `[36]` and `[60, 61, 63, 64]` |
|---|---|---|---|---|---|
| mro-easy | 2517 | 535.853 | 536.149 (+0.296) | 26965 | yes |
| mro-easy | 2926 | 579.451 | 579.550 (+0.099) | 29298 / 29299 | yes |
| mro-easy | 5418 | 2462.069 | 2462.869 (+0.800) | 127248 / 127249 | no activation then |
| mro-easy | 6892 | 2941.078 | 2941.179 (+0.101) | 152852 | yes |
| mro-easy | 7108 | 2977.884 | 2978.081 (+0.197) | 154839 | yes |
| mro-easy | 7315 | 3019.483 | 3019.581 (+0.098) | 157056 | yes |
| E1026 | 985 | 175.690 | 175.890 (+0.200) | 8759 / 8760 | no: activation 176.190 |
| E1026 | 1692 | 299.093 | 300.192 (+1.099) | 15359 | no activation then |
| E1026 | 2386 | 447.294 | 447.495 (+0.201) | 23027 / 23028 | yes |
| E1026 | 3059 | 580.398 | 581.396 (+0.998) | 30105 / 30106 | no activation then |
| E994 run 02 | 2149 | 350.499 | 350.595 (+0.096) | 18021 / 18022 | no: activation 350.796 |

The round 33 review read manu, e1285 and spike-circuit (chain `08328954-ebabd6fc`) as well: the
two `[3]` appear in 24 of 24 modes (manu 5814's two are 0.1 s apart, in two rows).

READ (server `pursuit::session` module docs, earlier rounds): entity 1 `[3]` is sent once per
participant the escape state takes into its list (36 of 36 joins; one per CopMap member at a
re-spot). That the two at the creation are the pursued and the creation cop is INFERRED from it.

NOT TRACED: the client's receiver of entity 1 event 3 on the pursuit mode, and what times the row
that carries the two events (0.096 to 1.099 s after the creation).

## Proposed scenario

    # Evidence [OBSERVED]: 11 of 11 pursuit modes of mro-easy, E1026 and E994 run 02 (table
    #   above), 24 of 24 with manu, e1285 and spike-circuit. NOT TRACED in the client.
    @PUR-ACT-ROW-005
    Scenario: A pursuit's mode names its two first participants to the escape state
      Given a pursuit whose game mode has just been created for the pursued and one police car
      When the mode sends its first events
      Then the mode's escape state receives one participant event for each of the two
      And no other event of the mode comes before them
      And where the mode is created active they share the row of the activation's events

## Built

Server round 33 (commit 160ae316): `pursuit::session::Session::start` sends the two
`logic(Mode, 1, [3])` carriers right after the creation's three plbs. Tests:
`pursuit::session::tests::creation_sends_the_plb_the_mode_and_its_three_plbs` and
`escape_sends_code_3_the_end_row_and_deletes_on_the_client_call` (expected values restated in
round 33; see `police-goal-lists-at-a-pursuits-outcome.md`, Restated expectations).

## Not built

- The row. Ours are in the creation's frame; officially a later row (+0.096 to +1.099 s).
- The shared row. Officially, where the mode is created active, the two `[3]` lead the
  activation's row (6 of 6). In the story case won-time-trial-020-nar (round 33 review) ours share
  that row for mode 388 only; for modes 427 and 474 our `[36]` and `[60, 61, 63, 64]` come 0.15 to
  0.2 s later in another row, so ours split them from the `[3]`.
