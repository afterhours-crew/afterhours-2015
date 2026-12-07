// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Runs against the actual, compiled Svelte application. Only the Tauri command
// and event transport is replaced, so every label, click and rendered result
// comes from the packaged frontend.
(() => {
  const {id, steps} = specCase;
  const text = steps.map(([keyword, step]) => keyword + " " + step);
  const remote = {url:"http://192.0.2.44:61000", token:"a".repeat(64)};
  const map = id.startsWith("LCH-MAP"), wizard = ["001","002","009","010"].some(n=>id==="LCH-UPD-"+n);
  const inFolder = id === "LCH-UPD-002" ? "G:/Need for Speed" : null;
  let settings = {game_dir:null, data_dir:null, player_name:null, avatar:null, first_run_done:!wizard, updates:{mode:"off",skipped_version:null}, last_server_tag:null, server:map ? remote:null, local_api:null, share_address:null, launches:0, support_shown_utc:null};
  const picker = ["LCH-UPD-003","LCH-UPD-004","LCH-UPD-005"].includes(id);
  const updates = ["LCH-UPD-007","LCH-UPD-008"].includes(id);
  if (updates) settings.updates.mode = id === "LCH-UPD-008" ? "ask" : text[1].match(/ in (Ask|Auto|Off) mode/)[1].toLowerCase();
  const nativeTimeout = window.setTimeout.bind(window);
  let checkedTimer = false, checkHealth;
  const nativeInterval = window.setInterval.bind(window);
  window.setInterval = (fn, delay, ...args) => {
    if (delay === 30000) checkHealth = () => fn(...args);
    return nativeInterval(fn,delay,...args);
  };
  window.setTimeout = (fn, delay, ...args) => delay === 8000 && updates
    ? nativeTimeout(()=>{checkedTimer=true;fn(...args);},50) : nativeTimeout(fn,delay,...args);
  let online = true;
  const entry = {id:"0123456789abcdef",name:"Garage PC",...remote,added_utc:"2026-10-20T10:00:00Z",last_seen_utc:"2026-10-20T10:00:00Z",last_version:"0.5.0",last_capabilities:["profile","car-images","api"],last_played_utc:null};
  const reach = () => ({id:entry.id, state:online?"online":"unreachable",checked_utc:new Date().toISOString(),version:"0.5.0",capabilities:entry.last_capabilities,session:null,game_running:false,saves:1});
  const calls = [], handlers = new Map(), callbacks = new Map(), errors = [];
  const ok = value => ({kind:"ok",value});
  const tilePixel = "data:image/png;base64," + specCase.png;
  const entries = {version:1,servers:[],in_use:null,close_action:"ask",this_pc:{last_played_utc:null}};
  if (picker && id !== "LCH-UPD-004") entries.servers.push(entry);
  const report = {version:1, asset:"fixture map",built:false,directory:"not-the-remote",file_pattern:"{level}-{column}-{row}.png",files:1,fingerprint:"selected-fingerprint",formats:{},full_size:256,game_directory:"server",levels:[{level:0,tiles_per_side:1,size:256,tiles:1}],missing:[],tile_size:256,warnings:[],world:{min_x:-100,min_z:-100,max_x:100,max_z:100}};
  const frame = {version:1,event:"map-feed",utc:"2026-10-20T15:52:13Z",frame:42,skipped:0,worlds:[{connection:1,persona_id:"77",world_ms:1000,drivers:[{participant:7,x:0,y:0,z:0,heading:90,speed:5}],traffic:[{id:17,x:30,y:0,z:-20,heading:10}],rivals:[{id:3,x:-30,y:0,z:20,heading:null}],traffic_ring:null,omitted:0}]};
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {unregisterListener(){}};
  window.__TAURI_INTERNALS__ = {
    metadata:{currentWindow:{label:"main"},currentWebview:{label:"main"}},
    transformCallback(fn) { const i=callbacks.size+1; callbacks.set(i,fn); return i; },
    unregisterCallback(i) { callbacks.delete(i); },
    convertFileSrc(path, protocol) {
      calls.push(["image",path,protocol]);
      return protocol === "afterhours" && (path === "content/map-images/selected-fingerprint/0-0-0.png"
        || path === "content/car-images/selected-fingerprint/car.png") ? tilePixel : "";
    },
    async invoke(command, args) {
      calls.push([command,args]);
      switch (command) {
        case "plugin:event|listen": handlers.set(args.event,callbacks.get(args.handler)); return args.handler;
        case "plugin:window|is_maximized": return false;
        case "plugin:window|close": return;
        case "servers_list": return entries;
        case "servers_health": return entries.servers.map(reach);
        case "connection_log": return "";
        case "server_check": return {...reach(), url:remote.url, address:"192.0.2.44:61000", own:false, known_as:null};
        case "server_add":
          if (args.name!=="Garage PC" || args.pairing!=="192.0.2.44:61000/"+remote.token || !args.useNow) throw Error("wrong new server");
          entries.servers.push(entry); entries.in_use=entry.id; settings.server=remote; return entries;
        case "profile_list": return ok({version:1,profiles:[],warnings:[]});
        case "profile": {
          const selected = settings.server?.url === remote.url;
          const profile=structuredClone(specCase.profile);
          profile.identity.display_name=selected ? "Remote Driver" : "Original Driver";
          for (const car of profile.cars ?? []) {
            for (const pic of Object.values(car.image ?? {})) {
              if (pic) pic.file=selected ? "car-images/selected-fingerprint/car.png" : "car-images/other/car.png";
            }
          }
          return ok(profile);
        }
        case "plugin:updater|check": return {rid:1,version:"0.5.1",currentVersion:"0.5.0",body:"Release notes",rawJson:{server:{tag:"v0.5.0",executable_sha256:"1".repeat(64)}}};
        case "plugin:opener|open_url": return;
        case "session_activity": return {cli:{kind:"ok",state:"ready"},recorded:{kind:"none"},window_session:true};
        case "get_settings": return settings;
        case "save_settings": return settings = args.settings;
        case "app_info": return {launcher_version:"0.5.0",game_in_launcher_folder:inFolder,server:{path:"Afterhours.exe",version:"0.5.0",pinned_tag:"v0.5.0",capabilities:map ? ["map-feed","map-images","api"] : id==="LCH-UPD-004" ? ["profile","car-images"] : []},updater:{portable:inFolder!==null || id==="LCH-UPD-008" || text.some(t=>t.includes("extracted portable")),configured:updates},data_dir:"folder",user_name:null};
        case "detect_game_dirs": return inFolder ? [inFolder] : [];
        case "session_status": return ok({version:1,session:null});
        case "run_check": return ok({game_sha256:"1".repeat(64),server_sha256:"2".repeat(64),data_directory:"folder",compatibility_name:"EA Desktop",requires_administrator:false,machine_changes:[]});
        case "map_images": return ok(report);
        case "close_decision": return;
        default: throw Error("Unexpected native command: "+command);
      }
    },
  };
  window.addEventListener("error", event=>errors.push(String(event.message)));
  window.addEventListener("unhandledrejection", event=>errors.push(String(event.reason)));
  const send = (name, payload) => handlers.get(name)({event:name,id:1,payload});
  const any = name => calls.some(([what])=>what===name);
  const assert = (value,msg) => {if (!value) throw Error(msg);};
  const wait = async (probe, label) => {
    const end=Date.now()+3500;
    do {let value=probe(); if(value)return value; await new Promise(resolve=>setTimeout(resolve,30));}while(Date.now()<end);
    throw Error("Timed out: "+label);
  };
  const button = name => [...document.querySelectorAll("button")].find(el=>(el.getAttribute("aria-label")||el.textContent).trim()===name);
  const click = async name => (await wait(()=>{const b=button(name);return b&&!b.disabled&&b;},name)).click();
  const title = () => document.querySelector("#step-title")?.textContent.trim();
  const enter = (selector, value) => {const e=document.querySelector(selector); e.value=value;e.dispatchEvent(new Event("input",{bubbles:true}));};
  const row = () => [...document.querySelectorAll("button.srv")].find(el=>el.querySelector(".name")?.textContent==="Garage PC");
  function selectedPixel(image) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const context = canvas.getContext("2d");
    context.drawImage(image, 0, 0);
    return String(context.getImageData(0, 0, 1, 1).data) === "91,17,203,255";
  }
  async function openMap() {
    await click("Map");
    await wait(()=>document.querySelector("img.tile")?.naturalWidth,"decoded map image");
  }
  async function showCars() {
    await wait(()=>handlers.has("map-feed"),"map subscription");
    send("map-feed",frame);
    await wait(()=>document.querySelectorAll(".marker").length===3,"three visible markers");
  }
  async function run() {
    for (const step of text) switch (step) {
      case "Given the installed desktop launcher has no completed first run":
      case "Given the installed desktop launcher is outside the game folder on Windows":
      case "Given the extracted portable desktop launcher is outside the game folder on Windows":
      case "Given the player has not completed first run":
        assert(!settings.first_run_done && !inFolder,"clean settings required"); break;
      case "Given the portable desktop launcher sits beside the supported NFS16.exe":
        assert(!!inFolder,"expected adjacent game"); break;
      case "When the player selects the supported game folder, completes the check and enters a driver name":
        await wait(()=>title()==="Find your game","game folder");
        enter("#game","G:/Need for Speed"); await click("Next");
        await wait(()=>title()==="Check the files" && any("run_check"),"native check");
        await click("Next"); await wait(()=>title()==="Make your driver","driver name");
        enter("#name","Night Driver"); await click("Finish"); break;
      case "Then the first-run guide closes and the launcher garage opens":
        await wait(()=>document.querySelector('[aria-label="Tonight"]'),"garage");
        assert(settings.first_run_done && settings.player_name==="Night Driver" && settings.game_dir==="G:/Need for Speed","saved wizard choices"); break;
      case "When the player opens it for the first time":
      case "When the player opens the launcher":
        await wait(()=>any("app_info"),"launcher settings"); break;
      case "Then it goes directly to checking that installation":
        await wait(()=>title()==="Check the files" && any("run_check"),"automatic check");
        assert(settings.game_dir===inFolder && !button("Back"),"wrong directory or picker reachable"); break;
      case "Then the first-run guide asks the player to locate the game before checking the installation":
        await wait(()=>title()==="Find your game" && document.querySelector("#game"),"folder prompt");
        assert(!any("run_check"),"premature check"); break;
      case "Given the installed Windows desktop launcher is showing the first-run game-folder step":
      case "Given the extracted portable Windows desktop launcher is showing the first-run game-folder step":
        await wait(()=>title()==="Find your game","first run"); break;
      case "When the player closes that window":
        await click("Close"); break;
      case "Then the launcher permits the window to close normally without requesting a game or server session":
        await wait(()=>any("plugin:window|close"),"native close handoff");
        assert(!any("play_game")&&!any("start_session"),"game or session start requested"); break;
      case "Given one server is in use and another is saved in the desktop launcher":
      case "Given a saved server was reachable in the desktop launcher":
        await click("Server"); await wait(()=>row()?.querySelector(".status")?.textContent.trim()==="Online","online saved server"); break;
      case "When the player selects the other server's row to inspect it":
        row().click(); break;
      case "Then its details open and the previously used server remains in use":
        await wait(()=>[...document.querySelectorAll("h2")].some(h=>h.textContent==="Garage PC"),"view remote details");
        assert(document.querySelector("button.srv .status").textContent.trim()==="In use" && !any("server_use"),"browsing switched the active server"); break;
      case "When that server stops and the launcher checks it again":
        online=false; (await wait(()=>checkHealth,"scheduled health check"))(); break;
      case 'Then its row reads "Not reachable"':
        await wait(()=>row()?.querySelector(".status")?.textContent.trim()==="Not reachable","updated health label"); break;
      case "Given the desktop launcher has checked a second server's pairing code successfully":
        await click("Server"); await click("Add a server");
        await wait(()=>document.querySelector("#add-code"),"pairing form");
        enter("#add-name","Garage PC"); enter("#add-code","192.0.2.44:61000/"+remote.token); await click("Check");
        await wait(()=>button("Save and use") && any("server_check"),"pairing check accepted"); break;
      case "When the player chooses Save and use and opens Profile":
        await click("Save and use"); await wait(()=>entries.in_use===entry.id && document.body.innerText.includes("Remote Driver"),"selected profile");
        await click("Profile"); break;
      case "Then the desktop launcher shows the selected server's driver profile and car pictures":
        await wait(()=>[...document.querySelectorAll("main h1")].some(el=>el.textContent==="Remote Driver"),"remote driver in Profile");
        await wait(()=>[...document.querySelectorAll("main img.loaded")].some(el=>el.naturalWidth===1 && selectedPixel(el)),"remote car image");
        assert(calls.some(([c,p])=>c==="image" && p==="content/car-images/selected-fingerprint/car.png"),"wrong car image source"); break;
      case "Given a compatible newer launcher is available and the player has not skipped it":
      case "Given the player is using the portable desktop launcher in Ask mode": break;
      case "When the installed desktop launcher in Ask mode considers an update during a background check":
      case "When the installed desktop launcher in Auto mode considers an update while a game session is running":
      case "When the installed desktop launcher in Off mode considers an update without a manual check":
        await wait(()=>checkedTimer,"background check timer fired"); break;
      case "Then the player is offered the update":
        await wait(()=>document.querySelector('[aria-label="Launcher update"]') && button("Update"),"Ask mode update banner"); break;
      case "Then the installation waits":
        await wait(()=>any("session_activity"),"automatic installation consulted active session");
        assert(!any("plugin:updater|install") && !any("plugin:updater|download_and_install"),"installed during play"); break;
      case "Then the launcher makes no background check":
        assert(!any("plugin:updater|check"),"background check in Off mode"); break;
      case "When the player chooses Download on an available update":
        await click("Download"); break;
      case "Then the launcher asks the default browser to open that release's download page":
        await wait(()=>calls.some(([cmd,a])=>cmd==="plugin:opener|open_url" && a.url==="https://github.com/afterhours-crew/afterhours-2015-launcher/releases/tag/v0.5.1"),"native browser request"); break;
      case "Given this PC's shared server is running and no close preference was saved":
        settings.share_address="192.0.2.2";
        await wait(()=>handlers.has("close-ask"),"registered close handler"); break;
      case "When the player closes the desktop launcher and chooses Keep running":
        await click("Close"); await wait(()=>any("plugin:window|close"),"close requested");
        send("close-ask",{}); await click("Keep running"); break;
      case "Then the window closes and the shared server remains running":
        await wait(()=>calls.some(([cmd,a])=>cmd==="close_decision" && a.keep && !a.remember),"keep-once decision");
        assert(!any("stop_session"),"shared server stop requested"); break;
      case "Given the desktop launcher is following a reachable server with map images available":
      case "Given the selected server reports drivers, traffic and rivals in free roam":
        assert(settings.server.url===remote.url && report.files===1,"selected server"); break;
      case "When the player opens Map": await openMap(); break;
      case "Then the map displays the world's tiles from that server":
        assert(any("map_images") && selectedPixel(document.querySelector("img.tile")),"selected image not drawn");
        assert(calls.some(([c,p,proto])=>c==="image"&&proto==="afterhours"&&p==="content/map-images/selected-fingerprint/0-0-0.png"),"wrong map content"); break;
      case "Given vehicle markers from the selected server are visible":
        await openMap(); await showCars(); break;
      case "When the map receives an update showing that no world is running":
        send("map-feed",{...frame,frame:43,worlds:[]}); break;
      case "Then the old vehicle markers disappear":
        await wait(()=>document.querySelector("img.tile") && document.querySelectorAll(".marker").length===0,"clear markers"); break;
      case "When the player views the live map with all vehicle layers enabled":
        await openMap(); await showCars(); break;
      case "Then each vehicle has a marker at its reported position with its own category": {
        const pos = kind=>{const el=document.querySelector(".marker."+kind);assert(el,kind);return [parseFloat(el.style.left),parseFloat(el.style.top)];};
        const tile=document.querySelector("img.tile"), size=parseFloat(tile.style.width);
        const left=parseFloat(tile.style.left), top=parseFloat(tile.style.top);
        for (const [kind,x,z] of [["you",0,0],["traffic",30,-20],["rival",-30,20]]) {
          const [px,py]=pos(kind); assert(Math.abs(px-left-(x+100)*size/200)<1 && Math.abs(py-top-(z+100)*size/200)<1,"marker position: "+kind);
        } break;
      }
      default: throw Error("Unbound WebKit step: "+step);
    }
  }
  window.addEventListener("DOMContentLoaded",()=>run().then(()=>window.webkit.messageHandlers.result.postMessage("PASS")).catch(error=>window.webkit.messageHandlers.result.postMessage(String(error)+"; native="+JSON.stringify(calls.map(c=>c[0]))+"; errors="+errors+"; DOM="+document.body.innerText.slice(0,600))));
})();
