//! Compile against the desktop workspace's own rlib, independent of Steel.
use opencode_plugin_runtime::capabilities::{CapabilitySet, allows};
use opencode_plugin_runtime::sources::{self, Tier};
use opencode_plugin_spec::Capability;
use std::{env, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = env::args_os().nth(1).ok_or("missing fixture")?;
    for tier in [Tier::User, Tier::Dev] {
        let found = sources::read(tier, Path::new(&dir)).ok_or("no manifest")?;
        if let Some(error) = found.error {
            return Err(error.into());
        }
        let grant = CapabilitySet::from_iter([Capability::ServerWrite]);
        println!(
            "{tier:?} server-write absent={} granted={}",
            allows(tier, CapabilitySet::EMPTY, Capability::ServerWrite),
            allows(tier, grant, Capability::ServerWrite)
        );
        let files = found.origin.files();
        println!(
            "{tier:?} {:?} {}",
            files.iter().map(|f| &f.0).collect::<Vec<_>>(),
            found.origin.content_hash()
        );
    }
    Ok(())
}
