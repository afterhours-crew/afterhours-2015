# Garage client observations

These release checks describe the original player-visible results. Garage server contracts cover purchases, equipment, account records and reloads. The client interprets wrap recipe bytes and renders the selected assets. The line references below refer to the v0.3.0 [Garage Upgrades guide](../../docs/GARAGE-UPGRADES.md). E882 is the dated local research record *2026-10-14 – Garage upgrade persistence*.

## Client-owned observations

### GAR-PRT-007

Opening an ordinary purchased spare in the garage showed no Sell action.

Lines 536–542. E882 ordinary-spare menu census 753, issue 76.

### GAR-APP-005

Changing plate text, canceling the dialog and opening it again showed the previously saved text.

Lines 244–252. E882 live778 plate-dialog screenshots 48/49, 2026-10-15 20:36 UTC.

### GAR-TUN-002

With the extreme-grip tire installed and the Amy suspension unlock still unearned, handling tuning showed a fixed traction setting and locked spring stiffness.

Lines 499–507. E882 live592 screens 46–48 and the extreme-grip tire check.

## Observations supporting server scenarios

- **GAR-PRT-001**. Both parts stay equipped through a drive, garage return and full restart. Lines 58–64. E882 live43/44 combined a previously owned air filter and a newly bought cooling upgrade.

- **GAR-PRT-002**. The player cancels its purchase confirmation. Lines 325–340. E882 live227 canceled the SC-V2, and live244/246 purchased it for $10,900 and verified the restarted drive.

- **GAR-PRT-004**. The player selects the offer in the garage. The garage shows Insufficient Funds and the part remains unpurchased. Lines 304–309. E882 live515 selected a sway bar with a zero balance.

- **GAR-PRT-009**. The kit is marked equipped and its price is deducted once. The equipped label and resulting balance survive a full restart. Lines 78–87. E882 live478 audit 487 found no nitrous in the eight-upgrade batch. The separate kit purchase and restart are recorded in live489/496.

- **GAR-EQP-001**. The front shows the new rim in free roam and on garage return. Lines 105–124. E882 live60 front-only rim purchase and live71/72 tire-change check.

- **GAR-EQP-003**. The stock plate appearance returns with the accepted text. Lines 177–185 and 268–281. E882 live374/379 plate-fitting removal, garage and free roam.

- **GAR-EQP-004**. The player restores stock performance. The player restarts the game and server. The garage displays the saved dyno figures for the restored stock setup. Lines 66–73 and 293–302. E882 live515/519 reset eight upgrades and a 5 lb nitrous kit. The stock setup displayed 257 hp, 5.66 s 0–60 and 144 mph.

- **GAR-EQP-005**. The chosen wheels and their finish stay on the car in free roam and on garage return. Lines 89–96, 268–274. E882 live496, reset comparison 508.

- **GAR-EQP-006**. The stock parts remain through a drive, garage return and full restart. Lines 89–103. E882 live496/507 wheel-inclusive reset and restarted garage.

- **GAR-EQP-008**. The fitted hood and headlights appear in free roam and on garage return. Lines 105–114. E882 live58/60 verified a raised hood and taped headlights outdoors, on garage return and after restart.

- **GAR-EQP-009**. The player fits them, drives, returns to the garage and restarts. Both parts are still marked as equipped. The driving car shows the installed canards and the selected rear calipers where the wheels expose them. Lines 197–212. E882 live439/446 used Type III canards and an Endless rear caliper. In live478 the owner viewed red calipers through more open rims.

- **GAR-APP-001**. The front rim retains both colors and its selected size after garage return and restart. Lines 116–127. E882 live71/72 used green primary and yellow secondary paint. The yellow lip was indistinct outdoors at night.

- **GAR-APP-002**. The player confirms the change and restarts the game and server. The tint slider shows the saved setting. Lines 227–246. E882 live287/312, restarted tint slider screenshot 01.

- **GAR-APP-003**. The player has typed new plate text. The player accepts the text and opens another part editor. The accepted text stays on the car in free roam, on garage return and after restart. Lines 235–250. E882 live348/352 corrected plate edit, independent save and restart.

- **GAR-APP-006**. The first car shows its previously saved appearance. CAR-OWNERSHIP.md lines 17–22. E936 demonstrated selection and a preview only; the discard-on-switch rule comes from the shipped contract.

- **GAR-KIT-001**. The player cancels the purchase. The player confirms the purchase. The player pays the displayed kit price once. Lines 26–49. E882 live554 canceled, then crashed on purchase. Live574 bought the corrected Mustang Race Kit with nine included parts.

- **GAR-KIT-002**. The kit is visible in free roam and after garage return and restart. Lines 35–49. E882 live574 screenshots 28/35 and restarted live576.

- **GAR-KIT-003**. The player opens the covered hood menu. The game offers to restore stock before the hood can be changed. Lines 34–49. E882 live574 kit-covered Hood menu, live576 stock reset and audit 581.

- **GAR-TUN-001**. All three settings remain selected after free roam, garage return and a game/server restart. Lines 58–64, 499–507. E882 live43/44, live592 and live822 final garage.

- **GAR-TUN-003**. The stance menu offers height, rake, front and rear track, and front and rear camber. The car shows the lowered stance and angled front wheels outdoors. The player reverses which axle has negative camber and restarts. The front wheels appear upright and the rear wheels angled outdoors. Lines 509–523. E882 live592 highway check and live619/822 reverse-camber restart and outdoor views.

- **GAR-TUN-004**. The player has selected automatic gears. The player holds the throttle through the car’s normal first-gear upshift point. The car enters second gear without a manual shift. The player saves manual gears, restarts and repeats the same acceleration without shifting. The car stays in first gear. Lines 311–323. E882 live210 compared two-second launches in automatic and manual. Live244 checked manual after restart.

- **GAR-TUN-005**. The garage shows horsepower, acceleration and top speed for a changed performance setup. The player saves the performance edit and restarts the game and server. The garage shows the saved horsepower, acceleration and top speed for that car. Lines 58–73, 311–323. E882 live43/44 displayed 268 hp, 5.53 seconds from 0 to 60 and 147 mph after saving air-filter and cooling upgrades.

- **GAR-LIV-001**. The player saved two distinct library wraps, one with body paint and one with body paint and a decal. The player restarts and opens the library. Both entries are available. The player applies the wrap with the decal, saves and restarts again. The garage shows that wrap’s body paint and its saved decal appears in free roam. Lines 141–157. E882 live168/172 applied the saved yellow wrap with a rear-window stripe.

- **GAR-LIV-002**. The player has saved a wrap with body paint and a decal. The player previews an extra decal and different paint and chooses to lose the changes. The car returns to the saved body paint and original decal without the previewed changes. The saved decal is still visible after restart in the garage and free roam. Lines 177–185. E882 live374/379, original windshield decal and discarded additional decal/paint.

- **GAR-LIV-003**. A saved wrap contains multiple decals. The player moves one decal, changes the body paint and overwrites that library entry. After restart the same entry restores the new paint, the moved decal and the unchanged decals. Reopening the decal editor shows the saved position and scale. Lines 185–191. E882 live458/478 changed body paint to green and moved a rear-window stripe while retaining the windshield logo.

- **GAR-LIV-004**. The car has an equipped wrap with decals, custom body paint and a saved wheel finish. The player chooses Remove in the paint library. The car’s own factory body paint and removal of the equipped decals persist through a drive, garage return and restart. The saved wheel finish, plate text, performance parts and nitrous remain. Lines 98–103 and 185–191. E882 live496/507 factory reset and restart, reset comparison 508.
