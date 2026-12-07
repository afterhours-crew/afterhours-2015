# Driving observations from released clients

The server supplies the scene, vehicle, map, inventory and scoring updates used by the game. These playtest records describe what the retail client displayed, played or simulated.

| Previous scenario | Observation | Server coverage |
| --- | --- | --- |
| MUS-DIR-001 | In E1136 run 2, the owner heard music in the garage, on the road and again after returning. | WLD-LOAD-001 checks the parent and registration order through which the music director receives its state-machine link. Track selection and playback happen in the client. |
| MUS-DIR-002 | At a song change in the main garage view in E1137 after v0.5.0, the game showed its now-playing notification. | The client owns the song transition and notification. |
| TRF-POP-002 | In E982 the owner saw an ordinary traffic car continue after impact. A wedged car also remained stationary. | The nearest game client simulates the traffic car and decides whether and when it can move. TRF-POP-001 checks goal assignment, delegated movement and retention while the player is stopped. |

E866–E870 recorded the rollout camera, subsequent HUD and minimap, entrance prompt and repeat garage trips. E827 showed a moving car and positive speed on the HUD. E931 and E933 recorded the nitrous gauge and a full burn. E1019 recorded crash recovery and a return to the garage.

The REP playtests recorded overlapping popups, a purple 0–60 notification, the Perfect Nitrous label and matching-speed Crew REP. E933 and the free-roam REP investigation recorded the level-61 Speedhunters heart in the editor. The server regression scenarios exercise the scoring, banking and inventory the client consumed.
