// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Headless release-controller checks. Use the actual store and coordinator.
// Bare fields stand in for Svelte invalidation; these checks never assert DOM rendering.
import { expect, mock, test } from "bun:test";
import { join } from "node:path";

const source = process.env.AFTERHOURS_DESKTOP_SOURCE!;
const state = join(source, "src/lib/state");
const selected = process.env.AFTERHOURS_DESKTOP_SPEC_ID!;
const cases: [string, string][][] = JSON.parse(process.env.AFTERHOURS_DESKTOP_CASES!);
const native = {
  sessionActivity: mock(async () => ({ cli: { kind: "ok", state: "ready" }, recorded: { kind: "none" }, window_session: true })),
  serversHealth: mock(async () => [] as unknown[]),
  serversList: mock(async () => list),
  serverAdd: mock(async (_name: string, _pairing: string, _use: boolean) => list),
};
const entry = { id: "garage", name: "Garage", url: "http://127.0.0.1:61002", last_seen_utc: null };
const list = { version: 1, servers: [entry], in_use: "local", close_action: "ask", this_pc: {} };
const settings = { updates: { mode: "ask", skipped_version: null } };
const session = { settings, serverTag: "v0.5.0", refreshServer: mock(async () => {}),
  info: { launcher_version: "0.5.0", server: { pinned_tag: "v0.5.0" }, updater: { portable: false } } };
const download = mock(async () => {}), install = mock(async () => {});
const found = { version: "0.5.1", currentVersion: "0.5.0", notes: "Release", date: null,
  rawJson: { server: { tag: "v0.5.0", executable_sha256: "1".repeat(64) } }, download, install, close: async () => {} };
const check = mock(async () => found), open = mock(async (_url: string) => {}), switchRecords = mock(async () => {});
Object.assign(globalThis, { $state: <T>(value: T) => value });
mock.module("$lib/api/tauri", () => ({ inTauri: true, api: native, openUrl: open, checkForUpdate: check }));
mock.module("$lib/api/types", () => ({ emptyServers: () => ({...list, servers: [], in_use: null}) }));
mock.module(join(state, "session.svelte.ts"), () => ({ session }));
mock.module(join(state, "records.svelte.ts"), () => ({ records: { switchServer: switchRecords } }));
mock.module(join(state, "preview.ts"), () => ({ sampleMode: false }));
const { Updater } = await import(join(state, "updater.svelte.ts"));
const { ServersStore } = await import(join(state, "servers.svelte.ts"));
const { rowStatus } = await import(join(state, "serverpicker.ts"));

test(selected, async () => {
  for (const steps of cases) {
    const updater = new Updater(), servers = new ServersStore();
    const timers: (() => void)[] = [];
    const timeout = globalThis.setTimeout;
    for (const fn of [check, open, download, install, switchRecords, native.serverAdd]) fn.mockClear();
    list.in_use = "local";
    session.info.updater.portable = false;
    try {
      // Observe the actual scheduled background check without a clock delay or external updater.
      globalThis.setTimeout = ((fn: () => void) => { timers.push(fn); return timers.length; }) as typeof setTimeout;
      for (const [kind, step] of steps) {
        switch (kind + " " + step) {
          case "Given one server is in use and another is saved in the desktop launcher":
            servers.list = list; break;
          case "When the player selects the other server's row to inspect it":
            servers.browse(entry.id); break;
          case "Then its details open and the previously used server remains in use":
            expect(servers.shown).toBe(entry.id); expect(servers.inUse).toBe("local"); break;
          case "Given the desktop launcher has checked a second server's pairing code successfully":
            servers.list = list;
            native.serverAdd.mockImplementation(async (_name, _code, use) => {
              if (use) list.in_use = entry.id;
              return list;
            });
            break;
          case "When the player chooses Save and use and opens Profile":
            await servers.add("Garage", "fixture-pairing", true); break;
          case "Then the desktop launcher shows the selected server's driver profile and car pictures":
            expect(native.serverAdd).toHaveBeenCalledWith("Garage", "fixture-pairing", true);
            expect(servers.inUse).toBe(entry.id);
            expect(switchRecords).toHaveBeenCalled(); break;
          case "Given a saved server was reachable in the desktop launcher":
            native.serversHealth.mockResolvedValue([{id: entry.id, state:"online"}]);
            await servers.refreshHealth();
            expect(servers.healthOf(entry.id).state).toBe("online"); break;
          case "When that server stops and the launcher checks it again":
            native.serversHealth.mockResolvedValue([{id: entry.id, state:"unreachable"}]);
            await servers.refreshHealth(); break;
          case 'Then its row reads "Not reachable"':
            expect(rowStatus(entry, servers.healthOf(entry.id), false, new Date()).word).toBe("Not reachable"); break;
          case "Given a compatible newer launcher is available and the player has not skipped it":
            check.mockResolvedValue(found); break;
          case "When the installed desktop launcher in Ask mode considers an update during a background check":
          case "When the installed desktop launcher in Auto mode considers an update while a game session is running":
          case "When the installed desktop launcher in Off mode considers an update without a manual check":
            settings.updates.mode = step.match(/ in (Ask|Auto|Off) mode/)![1].toLowerCase();
            updater.start();
            expect(timers.length).toBe(1);
            timers.shift()!();
            await new Promise<void>((complete) => setImmediate(complete));
            break;
          case "Then the player is offered the update":
            expect(check).toHaveBeenCalledTimes(1); expect(updater.bannerVisible).toBe(true);
            expect(updater.step).toBe("banner"); expect(install).not.toHaveBeenCalled(); break;
          case "Then the installation waits":
            expect(updater.phase).toBe("waiting"); expect(install).not.toHaveBeenCalled(); break;
          case "Then the launcher makes no background check":
            expect(check).not.toHaveBeenCalled(); expect(updater.phase).toBe("idle"); break;
          case "Given the player is using the portable desktop launcher in Ask mode":
            session.info.updater.portable = true; settings.updates.mode = "ask"; break;
          case "When the player chooses Download on an available update":
            await updater.check(true); await updater.download(); break;
          case "Then the launcher asks the default browser to open that release's download page":
            expect(open).toHaveBeenCalledWith("https://github.com/afterhours-crew/afterhours-2015-launcher/releases/tag/v0.5.1");
            expect(updater.opened).toBe(true); expect(install).not.toHaveBeenCalled(); break;
          default: throw Error("Unbound desktop step: " + kind + " " + step);
        }
      }
    } finally { globalThis.setTimeout = timeout; }
  }
});
