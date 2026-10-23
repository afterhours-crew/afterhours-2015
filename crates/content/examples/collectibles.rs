// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Read-only installed collectible audit: the roster and every authored spot
//! with its key, position, extents, requirement, game mode and reward. No game
//! process or account access.
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args.len() > 2 || (args.len() == 2 && args[1] != "--cached") {
        return Err(
            "usage: collectibles GAME_DIRECTORY_OR_PREPARED_CONTENT_DIRECTORY [--cached]".into(),
        );
    }
    let content = if args.len() == 2 {
        nfs_content::collectibles::Content::load(
            &Path::new(&args[0]).join("collectible-content.json"),
        )?
    } else {
        let mut index = nfs_content::assets::AssetIndex::open(
            Path::new(&args[0]),
            &nfs_content::Options::default(),
        )?;
        nfs_content::collectibles::extract(&mut index)?
    };
    println!("{}", serde_json::to_string(&content.to_json())?);
    Ok(())
}
