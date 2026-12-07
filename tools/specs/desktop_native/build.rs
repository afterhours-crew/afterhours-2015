// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Compile the specified items straight from the checked-out GUI releases.
//! Tauri's IPC registration attribute is unnecessary in a host-side command probe.
use quote::ToTokens;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use syn::Item;

fn import(root: &Path, file: &str, names: &[&str], out: &str) {
    let path = root.join("src-tauri/src").join(file);
    println!("cargo:rerun-if-changed={}", path.display());
    let mut items = syn::parse_file(&fs::read_to_string(path).unwrap())
        .unwrap()
        .items;
    let mut code = String::new();
    for &name in names {
        if let Some((ty, method)) = name.split_once("::") {
            let item = items
                .iter()
                .find_map(|i| {
                    let Item::Impl(i) = i else { return None };
                    if i.self_ty.to_token_stream().to_string() != ty {
                        return None;
                    };
                    i.items.iter().find_map(|part| match part {
                        syn::ImplItem::Fn(f) if f.sig.ident == method => Some(f),
                        _ => None,
                    })
                })
                .unwrap_or_else(|| panic!("{file} does not define {name}"));
            code.push_str(&format!("impl {ty} {{ {} }}\n", item.to_token_stream()));
            continue;
        }
        let item = items
            .iter_mut()
            .find(|item| match item {
                Item::Enum(t) => t.ident == name,
                Item::Const(t) => t.ident == name,
                Item::Static(t) => t.ident == name,
                Item::Struct(t) => t.ident == name,
                Item::Fn(f) => f.sig.ident == name,
                Item::Impl(i) => format!("impl {}", i.self_ty.to_token_stream()) == name,
                _ => false,
            })
            .unwrap_or_else(|| panic!("{file} does not define {name}"));
        if let Item::Fn(f) = item {
            f.attrs
                .retain(|a| a.path().segments.first().is_none_or(|s| s.ident != "tauri"));
        }
        code.push_str(&item.to_token_stream().to_string());
        code.push('\n');
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(out),
        code,
    )
    .unwrap();
}

fn main() {
    println!("cargo:rerun-if-env-changed=AFTERHOURS_DESKTOP_SOURCE");
    println!("cargo:rerun-if-env-changed=AFTERHOURS_DISCORD_SOURCE");
    let desktop = PathBuf::from(env::var_os("AFTERHOURS_DESKTOP_SOURCE").unwrap());
    import(
        &desktop,
        "settings.rs",
        &[
            "Settings",
            "UpdateMode",
            "UpdateSettings",
            "LocalApi",
            "RemoteServer",
            "read",
        ],
        "settings.rs",
    );
    import(
        &desktop,
        "updates.rs",
        &["PORTABLE_MARKER", "is_portable"],
        "portable.rs",
    );
    import(
        &desktop,
        "connection.rs",
        &[
            "Endpoint",
            "ApiRecord",
            "REQUEST_TIMEOUT",
            "Response",
            "Head",
            "parse_head",
            "parse_response",
            "Endpoint::remote",
            "Endpoint::local",
            "Endpoint::head",
            "Endpoint::connect",
            "Endpoint::send_bounded",
            "Endpoint::from_record",
        ],
        "http.rs",
    );
    import(
        &desktop,
        "lib.rs",
        &["AppState::server_endpoint"],
        "endpoint.rs",
    );
    import(
        &desktop,
        "images.rs",
        &[
            "content_file",
            "content_response",
            "MAX_PICTURE",
            "FETCH_ATTEMPTS",
            "FETCH_AT_ONCE",
            "Slots",
            "Slot",
            "impl Slots",
            "impl Slot < '_ >",
            "FETCH_SLOTS",
            "PICTURE_FAILURE_LOGGED",
        ],
        "images.rs",
    );
    import(
        &desktop,
        "detect.rs",
        &[
            "GAME_EXECUTABLE",
            "game_in",
            "GameSource",
            "GameFolder",
            "game_folder",
        ],
        "detect.rs",
    );
    import(
        &desktop,
        "connection.rs",
        &["ClosePlan", "CloseChoice", "close_choice", "close_plan"],
        "connection.rs",
    );
    import(
        &desktop,
        "servers.rs",
        &["CloseAction", "THIS_PC", "close_decision"],
        "servers.rs",
    );
    println!("cargo:rustc-check-cfg=cfg(discord_release)");
    if let Some(discord) = env::var_os("AFTERHOURS_DISCORD_SOURCE") {
        println!("cargo:rustc-cfg=discord_release");
        let discord = PathBuf::from(discord);
        import(&discord, "pin.rs", &["BUNDLED_SERVER_STEM"], "pin.rs");
        import(
            &discord,
            "server.rs",
            &[
                "OVERRIDE_ENV",
                "Source",
                "Server",
                "bundled_file_name",
                "resolve",
            ],
            "identity.rs",
        );
        import(
            &discord,
            "settings.rs",
            &[
                "Settings",
                "UpdateMode",
                "UpdateSettings",
                "LocalApi",
                "RemoteServer",
            ],
            "discord_settings.rs",
        );
        import(&discord, "cli.rs", &["CliResult"], "cli.rs");
        import(
            &discord,
            "discord.rs",
            &[
                "APPLICATION_ID",
                "IMAGE_KEY",
                "Activity",
                "impl Activity",
                "Desired",
                "Model",
                "impl Model",
            ],
            "discord.rs",
        );
        import(
            &discord,
            "discord/helper.rs",
            &["Command", "Published", "impl Published", "serve"],
            "publish.rs",
        );
    }
}
