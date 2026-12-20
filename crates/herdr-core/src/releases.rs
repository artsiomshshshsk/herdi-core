//! Offline release helpers: automatic remote downloads are compiled out in Herdi Core.

use crate::rpc::RpcError;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
pub struct Manifest {
    pub version: String,
    pub generation: u32,
    pub targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
pub struct Target {
    pub url: String,
    pub sha256: String,
}

fn disabled() -> RpcError {
    RpcError::new(
        "disabled",
        "remote release downloads are compiled out in Herdi Core",
        "use `herdi-core update --from <file>` or reinstall from GitHub Releases",
    )
}

pub fn manifest(_version: Option<&str>, _scratch: &Path) -> Result<Manifest, RpcError> {
    Err(disabled())
}

pub fn download(_m: &Manifest, _target: &str, _scratch: &Path, _bundle: bool) -> Result<PathBuf, RpcError> {
    Err(disabled())
}

pub fn fetch(_m: &Manifest, _target: &str, _scratch: &Path) -> Result<PathBuf, RpcError> {
    Err(disabled())
}

/// A private folder for one operation, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Result<Scratch, RpcError> {
        let dir = std::env::temp_dir()
            .join(format!("herdi-scratch-{}-{}", std::process::id(), crate::platform::random_hex()));
        std::fs::create_dir_all(&dir).map_err(|e| RpcError::internal(e.to_string()))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn this_target() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}
