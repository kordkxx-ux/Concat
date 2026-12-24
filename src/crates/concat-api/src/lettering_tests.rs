// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

use std::path::Path;

use serde_json::{Value, json};

use concat_footage::store::{Key, Store};

use super::*;
use crate::beats::Song;
use crate::message::BeatInfo;
use crate::{AppDirs, Request, Response};

const FONT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../concat-text/fonts/RussoOne-Regular.ttf"
);

/// An API in a scratch folder with one open project.
struct Desk {
    api: Api,
    scratch: tempfile::TempDir,
    path: String,
}

impl Desk {
    fn new() -> Desk {
        let scratch = tempfile::tempdir().expect("scratch");
        let api = Api::with_dirs(
            AppDirs {
                config: scratch.path().join("config"),
                data: scratch.path().join("data"),
            },
            std::sync::Arc::new(|_| {}),
        );
        let path = scratch.path().join("Cut").to_string_lossy().into_owned();
        let mut desk = Desk { api, scratch, path };
        let location = desk.scratch.path().to_string_lossy().into_owned();
        desk.ask(
            "project.create",
            json!({ "location": location, "name": "Cut" }),
        )
        .expect("a project");
        desk
    }

    fn ask(&mut self, method: &str, mut params: Value) -> Result<Value, ApiError> {
        params["method"] = json!(method);
        if params["path"].is_null() {
            params["path"] = json!(self.path);
        }
        let request: Request = serde_json::from_value(params).expect("a request");
        match self.api.dispatch(request) {
            Response::Result(reply) => Ok(serde_json::to_value(reply).expect("JSON")),
            Response::Error(error) => Err(error),
        }
    }

    fn edit(&mut self, command: Value) -> Value {
        self.ask("edit.apply", json!({ "command": command }))
            .expect("edited")
    }

    fn title(&mut self, words: &str, start: f64, seconds: f64) -> String {
        let view = self.edit(json!({
            "op": "addTextClip", "start": start, "duration": seconds,
            "style": { "content": words, "fontFamily": "Russo One", "fontSize": 0.2 },
        }));
        view["createdId"].as_str().expect("made").to_owned()
    }

    /// Ten seconds of silence at the start, heard to have a beat every
    /// half a second.
    fn song(&mut self) {
        let file = self.scratch.path().join("song.wav");
        let bytes = 160_000u32;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(8_000u32.to_le_bytes());
        wav.extend(16_000u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        wav.resize(44 + bytes as usize, 0);
        std::fs::write(&file, wav).expect("written");
        let view = self
            .ask("media.import", json!({ "file": file }))
            .expect("imported");
        self.edit(
            json!({ "op": "addClipAtFirstFree", "mediaId": view["createdId"], "start": 0.0 }),
        );
        let beats = (0..20)
            .map(|index| BeatInfo {
                time: f64::from(index) * 0.5,
                bar: index % 4 == 0,
                force: 1.0,
            })
            .collect();
        Store::open(&self.api.dirs).put(
            &Key::of(&file).expect("a key"),
            "first",
            &Song {
                beats,
                tempo: Some(120.0),
                drop: None,
            },
        );
    }

    /// How many pixels of the frame at `time` are lit.
    fn lit(&mut self, time: f64) -> usize {
        let output = self.scratch.path().join("Cut").join("frame.png");
        self.ask(
            "preview.frame",
            json!({ "time": time, "output": output, "width": 320, "height": 180 }),
        )
        .expect("a frame");
        lit(&output)
    }
}

/// The bright pixels of a PNG.
fn lit(file: &Path) -> usize {
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(file).expect("there"),
    ));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).expect("pixels");
    pixels[..info.buffer_size()]
        .chunks(info.color_type.samples())
        .filter(|pixel| pixel[0] > 128 && pixel.get(3).is_none_or(|alpha| *alpha > 128))
        .count()
}

#[test]
fn letters_land_one_a_beat_then_between_beats_then_together() {
    let beats = [0.0, 1.0, 2.0, 3.0];
    assert_eq!(land(3, &beats), [(0.0, 0), (1.0, 1), (2.0, 2)]);
    assert_eq!(
        land(6, &beats),
        [(0.0, 0), (0.5, 1), (1.0, 2), (1.5, 3), (2.0, 4), (2.5, 5)]
    );
    let many = land(40, &beats);
    assert_eq!(many.len(), 13);
    assert_eq!(many[0], (0.0, 0));
    assert!(many.windows(2).all(|two| two[0].1 < two[1].1));
    // Beats already as close as letters may land are not halved.
    assert_eq!(land(4, &[0.0, 0.15]), [(0.0, 0), (0.15, 2)]);
}

#[test]
fn a_letter_keeps_its_marks_and_a_word_its_letters() {
    // й written as и and a breve is one letter of two characters.
    let text = "Мои\u{306} бит\n👨‍👩‍👧!";
    assert_eq!(
        units(text, LandingUnit::Letter),
        [
            (0, 1),
            (1, 2),
            (2, 4),
            (5, 6),
            (6, 7),
            (7, 8),
            (9, 14),
            (14, 15)
        ]
    );
    assert_eq!(units(text, LandingUnit::Word), [(0, 4), (5, 8), (9, 15)]);
    assert!(units(" \n", LandingUnit::Word).is_empty());
}

#[test]
fn the_fonts_say_what_they_can_write() {
    let mut desk = Desk::new();
    let fonts = desk
        .ask("fonts.list", json!({ "text": "Привет" }))
        .expect("listed");
    let of = |fonts: &Value, family: &str| {
        fonts
            .as_array()
            .expect("a list")
            .iter()
            .find(|font| font["family"] == family)
            .cloned()
    };
    let russo = of(&fonts, "Russo One").expect("carried");
    assert_eq!(russo["source"], "bundled");
    assert_eq!(russo["covers"], true);
    assert_eq!(russo["file"], Value::Null);
    let anton = of(&fonts, "Anton").expect("carried");
    assert_eq!(anton["covers"], false);
    // What only stands in for a script is not offered.
    assert!(of(&fonts, "Noto Sans Thai").is_none());
    assert!(
        fonts
            .as_array()
            .expect("a list")
            .iter()
            .all(|font| font["source"] != "system" || font["covers"] == true)
    );
}

#[test]
fn an_imported_font_is_the_persons_own_and_draws() {
    let mut desk = Desk::new();
    let junk = desk.scratch.path().join("junk.ttf");
    std::fs::write(&junk, b"not a font").expect("written");
    assert!(desk.ask("fonts.import", json!({ "file": junk })).is_err());

    // A face the app carries, under a name it does not.
    let mut bytes = std::fs::read(FONT).expect("the font");
    for name in [
        "Russo One"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<u8>>(),
        b"Russo One".to_vec(),
    ] {
        let wide = name.len() > 9;
        let at: Vec<usize> = bytes
            .windows(name.len())
            .enumerate()
            .filter(|(_, held)| *held == name)
            .map(|(at, _)| at)
            .collect();
        for at in at {
            bytes[at + usize::from(wide)] = b'M';
        }
    }
    let file = desk.scratch.path().join("mine.ttf");
    std::fs::write(&file, bytes).expect("written");
    let kept = desk
        .ask("fonts.import", json!({ "file": file }))
        .expect("kept");
    assert_eq!(kept[0]["family"], "Musso One", "{kept}");
    assert_eq!(kept[0]["source"], "own");
    let own = kept[0]["file"].as_str().expect("its file").to_owned();
    std::fs::remove_file(&file).expect("gone");
    assert!(Path::new(&own).is_file(), "the copy stays");

    let card = |desk: &mut Desk, family: &str| {
        let card = desk
            .ask(
                "titles.card",
                json!({ "style": { "content": "Бит", "fontFamily": family }, "clear": true }),
            )
            .expect("drawn");
        std::fs::read(card["path"].as_str().expect("a path")).expect("there")
    };
    let mine = card(&mut desk, "Musso One");
    assert_eq!(mine, card(&mut desk, "Russo One"), "the same letters");
    assert_ne!(mine, card(&mut desk, "Inter"));
}

#[test]
fn the_ready_looks_come_with_their_styles_and_draw() {
    let mut desk = Desk::new();
    let presets = desk
        .ask("titles.presets", json!({ "text": "Ритм" }))
        .expect("listed");
    let presets = presets.as_array().expect("a list");
    let covering = presets
        .iter()
        .filter(|preset| preset["covers"] == true)
        .count();
    assert!(covering >= 14, "{covering} looks can write Russian");
    for preset in presets
        .iter()
        .filter(|preset| preset["language"] == "Cyrillic")
    {
        assert_eq!(preset["covers"], true, "{}", preset["id"]);
        let card = desk
            .ask("titles.card", json!({ "style": preset["style"] }))
            .expect("drawn");
        assert_eq!(card["width"], 320);
        assert!(Path::new(card["path"].as_str().expect("a path")).is_file());
    }
    assert!(
        desk.ask("titles.card", json!({ "style": { "content": " " } }))
            .is_err()
    );
}

#[test]
fn letters_land_on_the_beats_of_the_song_and_not_before() {
    let mut desk = Desk::new();
    let alone = desk.title("РИТМ", 1.3, 4.0);
    let why = desk
        .ask("titles.beats", json!({ "clipId": alone, "by": "letter" }))
        .expect_err("no song");
    assert!(why.message.contains("no song"), "{why}");
    desk.song();

    let landing = desk
        .ask("titles.beats", json!({ "clipId": alone, "by": "letter" }))
        .expect("landed");
    let starts: Vec<f64> = landing["words"]
        .as_array()
        .expect("words")
        .iter()
        .map(|word| word["start"].as_f64().expect("a time"))
        .collect();
    // Beats at 1.5, 2.0, 2.5 and 3.0 of the timeline.
    for (start, beat) in starts.iter().zip([0.2, 0.7, 1.2, 1.7]) {
        assert!((start - beat).abs() < 1e-3, "{starts:?}");
    }
    assert_eq!(starts.len(), 4);

    let whole = desk.lit(4.5);
    desk.edit(
        json!({ "op": "updateClip", "clipId": alone, "patch": { "text": {
        "content": "РИТМ", "fontFamily": "Russo One", "fontSize": 0.2,
        "words": landing["words"], "wordLooks": landing["wordLooks"],
    } } }),
    );
    let seen: Vec<usize> = [1.4, 1.9, 2.4, 2.9, 4.5]
        .into_iter()
        .map(|time| desk.lit(time))
        .collect();
    assert_eq!(seen[0], 0, "nothing before the first beat");
    assert!(seen.windows(2).all(|two| two[0] < two[1]), "{seen:?}");
    // A letter painted apart from its neighbour may round one edge pixel
    // differently; the word stands where it stood.
    assert!(seen[4].abs_diff(whole) * 20 < whole, "{seen:?} {whole}");
}

#[test]
fn a_view_counts_its_steps() {
    let mut desk = Desk::new();
    let first = desk.edit(json!({
        "op": "addTextClip", "start": 0.0, "duration": 2.0, "style": { "content": "А" },
    }));
    assert_eq!(first["undoDepth"], 1);
    let id = first["createdId"].clone();
    for size in [0.1, 0.2] {
        let view = desk
            .ask(
                "edit.apply",
                json!({
                    "command": { "op": "updateClip", "clipId": id,
                        "patch": { "text": { "content": "А", "fontSize": size } } },
                    "gesture": "text",
                }),
            )
            .expect("edited");
        assert_eq!(view["undoDepth"], 2, "one gesture, one step");
    }
    // The studio's whole edit: a font of the person's own, the look, a move.
    for colour in ["#ff0000", "#00ff00"] {
        let view = desk
            .ask(
                "edit.apply",
                json!({
                    "command": { "op": "batch", "commands": [
                        { "op": "addFont", "family": "Russo One", "path": FONT },
                        { "op": "updateClip", "clipId": id, "patch": {
                            "text": { "content": "Б", "fontFamily": "Russo One", "color": colour },
                            "motion": { "in": { "kind": "pop", "seconds": 0.5 } },
                        } },
                    ] },
                    "gesture": "studio",
                }),
            )
            .expect("edited");
        assert_eq!(view["undoDepth"], 3, "one gesture, one step");
    }
    for depth in [2, 1, 0] {
        let undone = desk.ask("edit.undo", json!({})).expect("undone");
        assert_eq!(undone["undoDepth"], depth);
        assert_eq!(undone["canUndo"], depth > 0);
    }
}
