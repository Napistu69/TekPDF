//! The local signature-image library: drawn, typed or imported signatures saved as PNG files
//! in TekPDF's own app-data folder, with an index.json beside them. Nothing leaves the computer.
//! These are pictures of a signature, not cryptographic signatures.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::annots::decode_png;
use crate::files::atomic_write;
use crate::model::{self, R};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SigEntry {
    pub id: String,
    pub name: String,
    /// "draw" | "type" | "image"
    pub kind: String,
    pub created: String,
    pub width: u32,
    pub height: u32,
}

pub struct Library {
    pub dir: PathBuf,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Library {
    pub fn new(dir: &Path) -> Library {
        Library { dir: dir.to_path_buf() }
    }

    fn index_path(&self) -> PathBuf {
        self.dir.join("index.json")
    }

    pub fn list(&self) -> Vec<SigEntry> {
        let mut v: Vec<SigEntry> = std::fs::read_to_string(self.index_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        v.retain(|e| valid_id(&e.id) && self.dir.join(format!("{}.png", e.id)).is_file());
        v
    }

    fn write_index(&self, v: &[SigEntry]) -> R<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        atomic_write(&self.index_path(), serde_json::to_string_pretty(v).map_err(|e| e.to_string())?.as_bytes())
    }

    pub fn add(&self, name: &str, kind: &str, png: &[u8]) -> R<SigEntry> {
        let pic = decode_png(png)?;
        if !["draw", "type", "image"].contains(&kind) {
            return Err("Unknown signature kind.".into());
        }
        let mut v = self.list();
        if v.len() >= 50 {
            return Err("The library holds up to 50 signatures. Delete one first.".into());
        }
        let id = model::unique_id("sig").replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "");
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        atomic_write(&self.dir.join(format!("{id}.png")), png)?;
        let name = name.trim().chars().take(60).collect::<String>();
        let e = SigEntry { id, name: if name.is_empty() { "Signature".into() } else { name }, kind: kind.into(), created: model::pdf_date_now(), width: pic.width, height: pic.height };
        v.push(e.clone());
        self.write_index(&v)?;
        Ok(e)
    }

    pub fn get(&self, id: &str) -> R<Vec<u8>> {
        if !valid_id(id) {
            return Err("Unknown signature.".into());
        }
        std::fs::read(self.dir.join(format!("{id}.png"))).map_err(|_| "That signature is no longer in the library.".to_string())
    }

    pub fn remove(&self, id: &str) -> R<()> {
        if !valid_id(id) {
            return Err("Unknown signature.".into());
        }
        let mut v = self.list();
        v.retain(|e| e.id != id);
        let _ = std::fs::remove_file(self.dir.join(format!("{id}.png")));
        self.write_index(&v)
    }

    /// Delete every saved signature.
    pub fn clear(&self) -> R<()> {
        if self.dir.exists() {
            std::fs::remove_dir_all(&self.dir).map_err(|e| format!("Could not clear signatures: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_list_get_remove_clear() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::new(&d.path().join("signatures"));
        assert!(lib.list().is_empty());
        let png = crate::fixtures::signature_png(40, 20);
        let e = lib.add("  My name  ", "draw", &png).unwrap();
        assert_eq!((e.name.as_str(), e.width, e.height), ("My name", 40, 20));
        assert_eq!(lib.list().len(), 1);
        assert_eq!(lib.get(&e.id).unwrap(), png);
        assert!(lib.add("x", "draw", b"not a png").is_err());
        assert!(lib.get("../index").is_err());
        lib.add("Two", "type", &png).unwrap();
        lib.remove(&e.id).unwrap();
        assert_eq!(lib.list().len(), 1);
        lib.clear().unwrap();
        assert!(lib.list().is_empty() && !lib.dir.exists());
    }
}
