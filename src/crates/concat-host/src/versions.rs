// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Versions of a project: the whole edit as it stood at one moment, kept
//! under a name in the project's own folder, to go back to on any day.
//!
//! Undo goes back step by step and forgets when the project closes. A
//! version is kept until somebody removes it. Going back to one is an
//! ordinary step, so it can be undone, and what was there before is kept
//! as a version too, in case the project closes first.
//!
//! Each is one JSON file, `versions/<when>.json`, with the document in it
//! as the document's own file has it: whoever looks for the files a
//! project still needs finds the ones a version names too.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use concat_doc::Document;
use concat_doc::model::Model;
use serde::{Deserialize, Serialize};

use crate::projects::replace_whole;

/// The folder in a project that holds its versions.
const FOLDER: &str = "versions";

/// How many of the versions nobody asked for are kept: the ones made
/// before going back.
const UNASKED: usize = 5;

/// The longest name, in letters.
const LONGEST: usize = 80;

/// What a version is, without the edit in it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// Its id, for going back to it.
    #[serde(default)]
    pub id: String,
    /// What the person called it; empty when it was kept by itself.
    pub name: String,
    /// When it was kept, in milliseconds since 1970.
    pub at: u64,
    /// How many clips it has.
    pub clips: usize,
    /// How long it is, in seconds.
    pub seconds: f64,
    /// Whether it was kept by itself, before going back to another.
    #[serde(default)]
    pub unasked: bool,
}

#[derive(Serialize)]
struct Written<'a> {
    #[serde(flatten)]
    version: &'a Version,
    document: serde_json::Value,
}

#[derive(Deserialize)]
struct Kept {
    document: serde_json::Value,
}

fn file_of(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("There is no version {id}"));
    }
    Ok(root.join(FOLDER).join(format!("{id}.json")))
}

/// Keeps `document`, `seconds` long, as a version of the project at `root`.
pub fn keep(
    root: &Path,
    document: &Document<Model>,
    seconds: f64,
    name: &str,
    unasked: bool,
) -> Result<Version, String> {
    let folder = root.join(FOLDER);
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("could not create {}: {error}", folder.display()))?;
    let mut at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default();
    // Two in one millisecond are still two, and the clock of a phone may
    // be set back: the newest kept is always the last.
    if let Some(last) = list(root).first() {
        at = at.max(last.at + 1);
    }
    let version = Version {
        id: at.to_string(),
        name: name.trim().chars().take(LONGEST).collect(),
        at,
        clips: document.items.len(),
        seconds,
        unasked,
    };
    let written = Written {
        version: &version,
        document: serde_json::from_str(&concat_doc::file::write(document))
            .map_err(|error| format!("could not write the version: {error}"))?,
    };
    let bytes = serde_json::to_vec(&written)
        .map_err(|error| format!("could not write the version: {error}"))?;
    replace_whole(&file_of(root, &version.id)?, &bytes)?;
    if unasked {
        for old in list(root)
            .iter()
            .filter(|version| version.unasked)
            .skip(UNASKED)
        {
            if let Err(error) = remove(root, &old.id) {
                log::warn!("versions: {error}");
            }
        }
    }
    Ok(version)
}

/// The versions of the project at `root`, newest first. A file that
/// cannot be read is left out, not an error: the others are still good.
pub fn list(root: &Path) -> Vec<Version> {
    let Ok(files) = std::fs::read_dir(root.join(FOLDER)) else {
        return Vec::new();
    };
    let mut versions: Vec<Version> = files
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let id = path.file_stem()?.to_str()?.to_owned();
            if path.extension()? != "json" || file_of(root, &id).is_err() {
                return None;
            }
            let bytes = std::fs::read(&path).ok()?;
            let mut version: Version = serde_json::from_slice(&bytes).ok()?;
            version.id = id;
            Some(version)
        })
        .collect();
    versions.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
    versions
}

/// The edit a version holds.
pub fn read(root: &Path, id: &str) -> Result<Document<Model>, String> {
    let file = file_of(root, id)?;
    let bytes = std::fs::read(&file).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => format!("There is no version {id}"),
        _ => format!("could not read {}: {error}", file.display()),
    })?;
    let kept: Kept = serde_json::from_slice(&bytes)
        .map_err(|error| format!("the version cannot be read: {error}"))?;
    let document = serde_json::to_vec(&kept.document)
        .map_err(|error| format!("the version cannot be read: {error}"))?;
    concat_doc::file::read(&document)
        .map(|opened| opened.document)
        .map_err(|error| error.to_string())
}

/// Removes a version for good. The edit that is open is not touched.
pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    let file = file_of(root, id)?;
    std::fs::remove_file(&file).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => format!("There is no version {id}"),
        _ => format!("could not remove {}: {error}", file.display()),
    })
}
