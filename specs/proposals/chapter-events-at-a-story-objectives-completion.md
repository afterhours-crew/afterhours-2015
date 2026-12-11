# The chapter's networked events when an event completes a story objective

Proposed for the owner's approval as a new behaviour of the story threads; nothing is built and
no approved file is changed. It is written here so that the evidence is not lost: the keyed MRO
comparison rows `drifttrial-023-nar` and `timetrial-020-nar-pursuit-overlap` report it as the
failing classes `entity gameplay/progression/progression#e107` and `#e141`. No scenario is
proposed yet, because what the client does with these events is not traced.

Labels: TRACED (address), OBSERVED (capture, world time in seconds), READ (file and line, or
asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## What the official host sends

OBSERVED: when a narrative event completes its story objective the official host sends two
`logic Fire` messages, each with one event, on the main progression ghost, with the "entity"
field naming one number per mission chapter. RAN
`cache/scratch/post-prologue/r32/drift/progscan.py` over the whole mro-easy and manu-easy
decodes (`progscan-mro.tsv`, `progscan-manu.tsv` beside it: every host fire and call on the
progression ghost). The fires after the session start, with the objective calls nearest to each
(`sN m0` the next objective, `sM m2` the completed one):

| Capture, time | Fire(s) | Nearest objective calls | Fire after the calls by |
| --- | --- | --- | --- |
| mro 258.243 | 2: [4], [34] | 257.250 `s11 m0`, `s4 m2` | +0.993 s |
| mro 477.747 (DriftTrial_023_NAR) | 107: [0], [24] | 477.848 `s145 m0`, `s140 m2` | -0.101 s |
| mro 622.845 | 2: [16] | none within 50 s | |
| mro 681.749 | 2: [29], [11] | 681.947 `s28 m0`, `s7 m2` | -0.198 s |
| mro 803.649 | 107: [2], [25] | 801.651 `s146 m0`, `s141 m2`; 802.552 `s30 m0`, `s28 m2` | +1.998 / +1.097 s |
| mro 1335.853 | 107: [27] | none | |
| mro 1805.360 | 107: [4], [26] | 1805.559 `s147 m0`, `s142 m2` | -0.199 s |
| mro 1887.963 | 107: [20], [9] | 1888.163 `s149 m0`, `s144 m2` | -0.200 s |
| mro 2127.467 (DriftTrial_025_NAR) | 18: [4], [17] | 2126.467 `s32 m0`, `s30 m2` | +1.000 s |
| mro 2359.068 | 112: [5], [24] | 2358.069 `s151 m0`, `s150 m2` | +0.999 s |
| mro 2640.569 | 112: [13]; 118: [7] | 2640.569 `s152 m0`, `s151 m2` | same row |
| mro 2760.676 | 141: [4], [38] | 2760.577 `s186 m0`, `s183 m2` | +0.099 s |
| mro 3041.381 (Time_Trial_020_NAR) | 141: [6], [39] | 3041.280 `s187 m0`, `s184 m2` | +0.101 s |
| mro 3221.180 | 2: [16] | none within 100 s | |
| manu 122.981 | 2: [38], [14] | 122.981 `s10 m0`, `s143 m0`, `s8 m2` | same row |
| manu 458.784 | 137: [31], [9] | 458.784 `s182 m0`, `s177 m2` | same row |
| manu 667.488 | 2: [0], [37] | 666.287 `s9 m0`, `s2 m2` | +1.201 s |
| manu 861.985 (DriftTrial_024_NAR) | 2: [2], [31] | 860.487 `s6 m0`, `s3 m2` | +1.498 s |
| manu 1045.390 | 8: [7] | 1045.390 `s4 m0`, `s12 m2` | same row |

Of the 23 objective-call rows of mro-easy after the start, 12 have such a fire within 2 s and 11
have none (377.443, 464.647, 487.849, 750.950, 811.549, 870.851, 1815.258, 2007.964, 2131.564,
2822.779, 3101.280). The client sends no call and no logic message on the progression ghost in the
three drift windows read. Its calls before the three drift fires are the event's own: the outro
sequence's completion `s0 m1` `[2077, 377]` at 477.586 (0.161 s before the fire at 477.747),
and the mode leave `s0 m0` at 2126.486 (0.981 s before 2127.467) and at 860.608 (1.377 s
before 861.985).

## What the fired rows are

The number in the fire's "entity" field is a registered event bus of the progression blueprint
and each event number a row of that bus's event table, not a role of the progression entity.
READ `crates/content/src/logic_events.rs` (`Event { bus, ordinal }`) and
`crates/server/src/progression.rs` (`debug_hides`, which this server already fires as (bus,
ordinal) on the main progression root at entry).

READ from the installation (RAN a throwaway installed test printing
`AssetIndex::network_events("gameplay/progression/progression")`, 418 client-networked rows on
165 buses; output `cache/scratch/post-prologue/r32/drift/probe-progression-events.log`, the test
file `zz_probe.rs` beside it, not committed):

| Bus | Chapter | First fired row | Second fired row |
| --- | --- | --- | --- |
| 107 | `missionchapters/crew01` | 0: debug-print controller #7, port 2089152613, to `PropertyDebugEntityData` #19 | 24: `ParticipantResultReporterEntityData` #59, port 89858563, to `InterfaceDescriptorData` #48 port 694773675 |
| 141 | `missionchapters/outlaw02` | 6: controller #13 to PropertyDebug #19 | 39: `ParticipantResultReporterEntityData` #61 to InterfaceDescriptor #55 port 694773675 |
| 18 | `missionchapters/style02` | 4: controller #8 to PropertyDebug #14 | 17: prefab `missionprefabs/messagefork_wonornot` #6, port 193462163, to InterfaceDescriptor #37 port 694773675 |
| 2 | `missionchapters/style01` | 2: controller #16 to PropertyDebug #22 | 31: `ParticipantResultReporterEntityData` #88 to InterfaceDescriptor #75 port 694773675 |

Port 2089152613 is the `PropertyDebugEntityData` input Hide (`DEBUG_HIDE` in `logic_events.rs`).
So the first fire of a pair is an objective's debug-print Hide, the kind of row this server
fires once at entry, sent again at the completion; the second is the chapter's result reporter
(or its won-or-not message fork) reaching the chapter's interface event 694773675, delivery
client and server. Crew 01's other fired rows: 2, 4 and 9 are the Hide rows of controllers #8,
#10 and #12; 25 is `ParticipantResultReporterEntityData` #60; 26 and 27 are
`ScoreResultFilterEntityData` #69 (to interface port 694773675) and #71 (to interface port
2909195786, delivery client only); 20 is a `TelemetryHookEntityData` row. The manu-easy fire on
bus 8 is `missionprefabs/repmintimelull` (an `EventAndGateEntityData` to a
`CompareBoolEntityData`).

INFERRED, not read: the 11 objective-call rows without a fire are delay or gate objectives, which
have no debug-print controller and no result reporter.

## Not built, and what is missing first

- Which objective each debug-print controller belongs to (the property connection that drives
  it), and whether the Hide is sent at completions only; activations were not checked.
- Which of this server's result senders each reporter, result filter and message-fork node is
  (cited by asset and index), so the networked row leaves when that node fires, for every story
  thread and not for these two events.
- The trace of what the client does with the chapter interface event 694773675 and with interface
  port 2909195786.
- The row. The fire is within 0.2 s of the objective's calls in 7 of the 12 mro-easy rows
  (-0.200 to +0.101 s) and 0.993 to 1.998 s after them in the other 5; in manu-easy it is in the
  calls' row twice and 1.201 and 1.498 s after them twice. Whether the later ones are authored
  delays in the chapters was not read.
