# Collectibles and the parts inbox

Status: content, persistence and an operator tool are implemented and
fixture-tested; the in-world activation is not. Nothing here has passed a live
check yet. Tracking issue: [#53](https://github.com/afterhours-crew/afterhours-2015/issues/53);
ownership research: [#188](https://github.com/afterhours-crew/afterhours-2015/issues/188).

## What the installed game authors

The roster `gameplay/gamemetadata/collectibles` lists 145 collectibles in five
families: 30 donut spots, 30 vistas, 24 donor cars (each awards a part), 10
urbex spots and 51 beatable roaming cars. Every placed spot (94) is a
schematic world part in an auto-loaded sub-level holding its server-side key
string (`Donut_001`), the required count, its game mode and, for donor cars,
the awarded part and a persisted phone message. The sub-world's own property
connections wire that key string into the prefab instance (donuts, vistas,
urbex spots) or the trigger-area instance (donor cars), and the prefab's
`Collected` output into the trigger; the extractor follows those connections,
because part names and roster IDs do not always agree (a donor car's trigger
can sit in a neighbouring content part).

The prefab's server-side flow is: participant enters the volume → the launcher
starts the family game mode → the participant logic scores (donuts via the
donut query, vistas and urbex spots via a cinematic sequence) → a result filter
sets a Boolean predicate → the persistence entity writes the account's
`CollectiblesTable` row and the client is notified (map icon, screenshot, HUD).

In the client's server code the persistence entity links the persistent
table and the Boolean predicate; a loaded row sets the predicate for that
player, a changed predicate sets the table's per-player Boolean store, and
the client notification entity sends the per-player "collected" state both
on load and on completion. The message persistence entity writes a message
whose asset has no attachments (every donor-car message) as a row of the
two-column `StaticMessage` table, `Asset` = the message asset's hash id and
`Read` = 0, keyed by the message manager's running message number; only
messages with attachment data go to the `DynamicMessage` ring (`Data` =
base64 of the payload, at most `DynamicMessageLimit` = 40 rows, a marker row
with `Asset` 0 at the next slot). The award transaction's item call was not
traced.

## Keys

`CollectiblesTable.CollectibleID` and the menu record key are the djb2-xor
hash (seed 5381, `h = h * 33 ^ byte`) of the lower-cased collectible ID, as
the client's persistence entity computes it. All 24 official records of the
reference account match; `nfs_content::collectibles::key` implements it.

## What this server does today

- `prepare-content` writes `collectible-content.json` (roster and spots with
  keys, positions, half extents, required counts, game modes, awarded parts
  and messages). `serve` validates it at start (`--collectible-content`).
- `nfs_services::collectibles::collect` completes one collectible for one
  account in a single retry-safe transaction: the table row (`Collected = 1`),
  the record behind My NFS → Collectibles, a donor car's part as a claimable
  item in the parts inbox (item state 8) and the `StaticMessage` row. A
  collected row is never written twice; unknown keys are refused.
- Claiming the part in the parts inbox sends Items operation 0x20 with the
  part's item id and the vehicle's item id (traced in the client's request
  serializer); `nfs_services::claim` makes the record owned under that
  vehicle exactly once and the reply carries the changed record. Every other
  Items operation the client can send (Award 1, Update 8, unknown bytes) is
  answered with the rejected transaction instead of silence, because an
  unanswered request leaves the game in its loading screen (E1130).
- The operator tool inspects and completes collectibles without the game:

```bash
nfs-server collectibles --state-directory <account-directory> --local-account <32 hex digits> --persistent-content <tables.json> --item-content <items.json> --collectible-content <collectible-content.json>
```

```bash
nfs-server collectibles --state-directory <account-directory> --local-account <32 hex digits> --persistent-content <tables.json> --item-content <items.json> --collectible-content <collectible-content.json> --collect Donut_002 --expected-generation <generation>
```

Stop the game and server and back up the account first. A completion through
the tool is an operator action for validating persistence and presentation,
not earned progression.

## Not done

- The world does not run the collectible game modes, so driving into a spot
  does nothing yet. The launcher, game-mode state and result nodes exist on
  the events branch; collectibles should reuse that engine once it is merged.
- The vista and donor-car screenshots (`ScreenshotId`) and the Pictures
  record upload are not established. The native code links its no-attachment
  message table by a name hash that is not resolved; `StaticMessage` is the
  table with that shape (`UgStaticMessages` has `MessageHash` and `Read`).
  The client restores a persisted message only when its asset is in the
  `GenesisMessages` collection, which holds none of the donor-part messages,
  so the row written here is not visible after a restart; the donor message
  appears only when the in-world flow sends it.
- Beatable cars are collected by beating a roaming rival, which belongs to the
  spontaneous-challenge work.
