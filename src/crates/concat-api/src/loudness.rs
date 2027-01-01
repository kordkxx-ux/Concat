// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `clips.loudness`: how loud a clip is in the edit, by the export's own
//! mix of it alone and BS.1770's measure.

use std::path::Path;

use concat_media::audio::{AudioClip, mix_pcm};
use concat_media::loudness::Meter;

use crate::message::ClipLoudness;
use crate::{Api, ApiError, ClipKind, facts};

impl Api {
    /// [`crate::Request::ClipsLoudness`], what is left of it once the edit
    /// has been read.
    pub(crate) fn loudness_work(
        &self,
        path: &str,
        clip_ids: &[String],
    ) -> Result<impl FnOnce() -> Result<Vec<ClipLoudness>, ApiError> + Send + 'static, ApiError>
    {
        let session = self.session(path)?;
        let document = session.document();
        let folder = Path::new(session.path());
        let mut parts: Vec<(String, Vec<AudioClip>)> = Vec::with_capacity(clip_ids.len());
        for clip_id in clip_ids {
            let clip = facts(&document, clip_id)?;
            let item = document
                .items
                .get(clip.id)
                .filter(|_| matches!(clip.kind, Some(ClipKind::Video | ClipKind::Audio)))
                .filter(|_| clip.media.as_ref().is_some_and(|media| media.has_sound))
                .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no sound")))?;
            let sequence = document
                .lanes
                .get(item.lane)
                .map(|lane| lane.sequence)
                .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} is on no lane")))?;
            let alone = concat_export::flatten::clips_of(
                &document,
                sequence,
                Some(&[clip.id]),
                Some(folder),
            );
            // A silenced clip is measured as it would be heard.
            let pieces = alone
                .iter()
                .flat_map(concat_export::audio_pieces)
                .collect();
            parts.push((clip_id.clone(), pieces));
        }
        Ok(move || {
            parts
                .into_iter()
                .map(|(clip_id, pieces)| {
                    let from = pieces
                        .iter()
                        .map(|piece| piece.start)
                        .fold(f64::INFINITY, f64::min);
                    let to = pieces
                        .iter()
                        .map(|piece| piece.start + piece.duration)
                        .fold(0.0, f64::max);
                    let mut meter = Meter::default();
                    if to > from {
                        mix_pcm(&pieces, &[], from, to, |bytes| {
                            meter.feed(bytes);
                            Ok(())
                        })
                        .map_err(|error| ApiError::failed(error.to_string()))?;
                    }
                    let heard = meter.read();
                    Ok(ClipLoudness {
                        clip_id,
                        lufs: heard.lufs,
                        peak: heard.peak,
                    })
                })
                .collect()
        })
    }
}
