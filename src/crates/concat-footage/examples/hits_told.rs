// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What `src/scripts/hits.py` fits the drum finder to: for every file given,
//! a line of JSON with each place something may have been hit, and the
//! finder's own answer as it stands.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use concat_footage::hits::{Hits, told_of};

fn main() -> Result<(), String> {
    for file in std::env::args().skip(1) {
        let path = Path::new(&file);
        let told = told_of(path).map_err(|halt| format!("{file}: {halt:?}"))?;
        let hits = Hits::hear(path, None, &AtomicBool::new(false), &mut |_| {})
            .map_err(|halt| format!("{file}: {halt:?}"))?;
        let times = |hits: &[concat_footage::hits::Hit]| -> Vec<f64> {
            hits.iter().map(|hit| hit.time).collect()
        };
        println!(
            "{}",
            serde_json::json!({
                "file": file,
                "told": told,
                "kicks": times(&hits.kicks),
                "snares": times(&hits.snares),
            })
        );
    }
    Ok(())
}
