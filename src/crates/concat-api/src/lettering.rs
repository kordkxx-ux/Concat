// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What a title can look like: the fonts it can be set in, the ready
//! looks, a card of any look, and its letters landing on the beats of the
//! song over it.

use std::collections::HashSet;
use std::path::Path;

use concat_doc::model as dm;
use concat_doc::{Document, Tick};
use concat_host::text_presets;
use unicode_segmentation::UnicodeSegmentation;

use crate::beats::known_song;
use crate::heads::{long, songs_over};
use crate::message::{FontInfo, FontSource, Landing, LandingUnit, TitlePreset, Written};
use crate::react::Piece;
use crate::{Api, ApiError, facts, wire};

/// How long before a title's end its last letter lands at the latest.
const LAST: f64 = 0.15;
/// The closest two letters land where beats are halved to make room.
const CLOSEST: f64 = 0.1;
/// How long a letter takes to land.
const LANDING: f64 = 0.18;
/// The most of a title's words its card draws.
const CARD_CHARS: usize = 28;

impl Api {
    /// [`crate::Request::FontsList`].
    pub(crate) fn fonts(&self, text: Option<&str>) -> Vec<FontInfo> {
        let own = text_presets::installed_fonts(&self.dirs);
        let files: Vec<String> = own.iter().map(|(_, file)| file.clone()).collect();
        let text = text.unwrap_or_default();
        let bundled = carried();
        self.titles.with_fonts(&files, |fonts| {
            let mut listed: Vec<FontInfo> = fonts
                .listed()
                .into_iter()
                .filter_map(|family| {
                    let file = own
                        .iter()
                        .find(|(name, _)| *name == family.name)
                        .map(|(_, file)| file.clone());
                    let source = if bundled.contains(family.name.as_str()) {
                        FontSource::Bundled
                    } else if file.is_some() {
                        FontSource::Own
                    } else {
                        FontSource::System
                    };
                    let weight = nearest(&family.weights, 400);
                    let has = |text: &str| fonts.missing(&family.name, weight, text).is_empty();
                    // A device's fonts are mostly one script each, there to
                    // stand in for letters another lacks, not to be picked.
                    if source == FontSource::System
                        && (stands_in(&family.name) || !has("Aa1") || !has(text))
                    {
                        return None;
                    }
                    Some(FontInfo {
                        covers: has(text),
                        family: family.name,
                        source,
                        weights: family.weights,
                        italic: family.italic,
                        file: file.filter(|_| source == FontSource::Own),
                    })
                })
                .collect();
            listed.sort_by_key(|font| match font.source {
                FontSource::Own => 0,
                FontSource::Bundled => 1,
                FontSource::System => 2,
            });
            listed
        })
    }

    /// [`crate::Request::FontsImport`].
    pub(crate) fn import_font(&self, file: &str) -> Result<Vec<FontInfo>, ApiError> {
        let families = text_presets::families_in(Path::new(file));
        if families.is_empty() {
            return Err(ApiError::invalid(format!("{file} is not a font")));
        }
        text_presets::install_font_file(&self.dirs, Path::new(file))
            .ok_or_else(|| ApiError::failed(format!("{file} could not be kept")))?;
        Ok(self
            .fonts(None)
            .into_iter()
            .filter(|font| families.contains(&font.family))
            .collect())
    }

    /// [`crate::Request::TitlesPresets`].
    pub(crate) fn title_presets(&self, text: Option<&str>) -> Vec<TitlePreset> {
        let text = text.unwrap_or_default();
        self.titles.with_fonts(&[], |fonts| {
            text_presets::all(&self.dirs)
                .into_iter()
                .map(|preset| {
                    // The file its font is in once it is kept with the
                    // person's own, as using it on the desktop does.
                    let font_file =
                        text_presets::install_font(&self.dirs, &preset).map(|(_, file)| file);
                    let style = &preset.style;
                    TitlePreset {
                        covers: font_file.is_some()
                            || fonts
                                .missing(&style.font_family, style.font_weight as u16, text)
                                .is_empty(),
                        style: wire::TextStyle::of(style),
                        id: preset.id,
                        name: preset.name,
                        language: preset.language,
                        offset_y: preset.offset_y,
                        font_file,
                    }
                })
                .collect()
        })
    }

    /// [`crate::Request::TitlesCard`].
    pub(crate) fn title_card(
        &self,
        style: &wire::TextStyle,
        clear: bool,
    ) -> Result<Written, ApiError> {
        let mut title = style.doc().map_err(ApiError::invalid)?;
        let words = title.content.trim();
        if words.is_empty() {
            return Err(ApiError::invalid("there are no words to draw"));
        }
        let short: String = words.graphemes(true).take(CARD_CHARS).collect();
        title.content = short.trim_end().to_owned();
        let files: Vec<String> = text_presets::installed_fonts(&self.dirs)
            .into_iter()
            .map(|(_, file)| file)
            .collect();
        let card = self
            .titles
            .look_card(&title, clear, &files)
            .map_err(ApiError::failed)?;
        let (width, height) = concat_host::titles::CARD_SIZE;
        Ok(Written {
            path: card.to_string_lossy().into_owned(),
            width,
            height,
        })
    }

    /// [`crate::Request::TitlesBeats`].
    pub(crate) fn landing(
        &self,
        path: &str,
        clip_id: &str,
        by: LandingUnit,
    ) -> Result<Landing, ApiError> {
        let document = self.session(path)?.document();
        let id = facts(&document, clip_id)?.id;
        let item = document
            .items
            .get(id)
            .ok_or_else(|| ApiError::invalid("no such clip"))?;
        let dm::Content::Title(title) = &item.content else {
            return Err(ApiError::invalid(format!("clip {clip_id} is not a title")));
        };
        let units = units(&title.content, by);
        if units.is_empty() {
            return Err(ApiError::invalid("the title has no letters"));
        }
        let beats = self.beats_over(&document, id, item)?;
        let times = land(units.len(), &beats);
        // The title's own time, which starts before the clip does where
        // its beginning was cut away.
        let shown = (item.offset - Tick::ZERO).display_seconds();
        let end = long(item);
        let words = times
            .iter()
            .enumerate()
            .map(|(index, &(at, first))| {
                let next = times.get(index + 1);
                let last = next.map_or(units.len(), |(_, first)| *first) - 1;
                wire::TimedWord {
                    start: shown + at,
                    end: shown + next.map_or(end, |(at, _)| *at),
                    from: units[first].0,
                    to: units[last].1,
                    keyword: false,
                }
            })
            .collect();
        let seen = |opacity: f64| wire::WordLook {
            opacity: Some(opacity),
            ..wire::WordLook::default()
        };
        Ok(Landing {
            words,
            word_looks: wire::WordLooks {
                upcoming: seen(0.0),
                // Set apart from the rest of the title although it looks
                // the same, so no letter shifts by the pair it makes with
                // the next as that one lands.
                said: seen(1.0),
                motion: Some(wire::WordMotion {
                    kind: "pop".to_owned(),
                    seconds: LANDING,
                }),
                ..wire::WordLooks::default()
            },
        })
    }

    /// The beats heard over a title, in seconds from its start, as far as
    /// a letter can still land on one.
    fn beats_over(
        &self,
        document: &Document<dm::Model>,
        id: dm::ItemId,
        item: &dm::Item,
    ) -> Result<Vec<f64>, ApiError> {
        let over = songs_over(document, id, item);
        let song = over
            .iter()
            .find_map(|(_, song)| Some((*song, known_song(&self.dirs, document, song)?)));
        let Some((song, heard)) = song else {
            return Err(ApiError::invalid(if over.len() > 1 {
                "nobody has listened for the beats here yet: beats.find on the song first"
            } else {
                "no song plays over this title"
            }));
        };
        let until = (long(item) - LAST).max(0.0);
        let mut beats: Vec<f64> = over
            .iter()
            .filter(|(_, other)| same_sound(other, song))
            .filter_map(|(_, other)| Piece::of(item, other))
            .flat_map(|piece| {
                heard
                    .beats
                    .iter()
                    .filter_map(|beat| piece.heard(beat.time))
                    .collect::<Vec<f64>>()
            })
            .filter(|at| (0.0..=until).contains(at))
            .collect();
        beats.sort_by(f64::total_cmp);
        beats.dedup_by(|b, a| *b - *a < 0.05);
        if beats.is_empty() {
            return Err(ApiError::invalid(
                "no beat of the song is heard while this title shows",
            ));
        }
        Ok(beats)
    }
}

fn carried() -> HashSet<&'static str> {
    text_presets::carried_families()
        .iter()
        .map(String::as_str)
        .collect()
}

/// Whether two clips play one sound.
fn same_sound(one: &dm::Item, other: &dm::Item) -> bool {
    match (&one.content, &other.content) {
        (dm::Content::Media(a), dm::Content::Media(b)) => {
            a.media == b.media && a.stream == b.stream
        }
        _ => false,
    }
}

/// A family named for the one script it draws: "Noto Sans Thai".
fn stands_in(family: &str) -> bool {
    ["Noto Sans ", "Noto Serif ", "Noto Naskh ", "Noto Color "]
        .iter()
        .any(|start| family.starts_with(start))
        && !matches!(
            family,
            "Noto Sans Mono" | "Noto Sans Display" | "Noto Serif Display"
        )
}

fn nearest(weights: &[u16], wanted: u16) -> u16 {
    weights
        .iter()
        .copied()
        .min_by_key(|weight| weight.abs_diff(wanted))
        .unwrap_or(wanted)
}

/// What of `text` lands on a beat, each as its first character and the one
/// past its last: every letter with the marks on it, or every word.
fn units(text: &str, by: LandingUnit) -> Vec<(u32, u32)> {
    let mut found: Vec<(u32, u32)> = Vec::new();
    let mut at = 0u32;
    let mut gap = true;
    for letter in text.graphemes(true) {
        let end = at + letter.chars().count() as u32;
        let space = letter.chars().all(char::is_whitespace);
        if !space {
            match (by, found.last_mut()) {
                (LandingUnit::Word, Some(word)) if !gap => word.1 = end,
                _ => found.push((at, end)),
            }
        }
        gap = space;
        at = end;
    }
    found
}

/// When `count` letters land on `beats`: for each landing its time and the
/// first letter of it. A letter a beat; where there are too few, letters
/// also land halfway between and then a quarter of the way, and past that
/// several land together.
fn land(count: usize, beats: &[f64]) -> Vec<(f64, usize)> {
    let mut times = beats.to_vec();
    for _ in 0..2 {
        if times.len() >= count {
            break;
        }
        let mut finer = Vec::with_capacity(times.len() * 2);
        for (index, &at) in times.iter().enumerate() {
            finer.push(at);
            if let Some(next) = times.get(index + 1)
                && (next - at) / 2.0 >= CLOSEST
            {
                finer.push((at + next) / 2.0);
            }
        }
        times = finer;
    }
    times.truncate(count);
    let places = times.len();
    times
        .into_iter()
        .enumerate()
        .map(|(index, at)| (at, index * count / places))
        .collect()
}

#[cfg(test)]
#[path = "lettering_tests.rs"]
mod tests;
