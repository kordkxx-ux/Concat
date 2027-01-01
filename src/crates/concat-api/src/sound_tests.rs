// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Voices set apart, the sound library and music turned down under speech,
//! each through the requests a front end sends, on a real voice.

use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;

/// Ten seconds of a man reading.
pub(crate) const VOICE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../concat-speech/voices/mark-f-smith.flac"
);

/// An API in a scratch folder, one open project in it, and what its jobs
/// said.
pub(crate) struct Desk {
    pub(crate) api: Api,
    scratch: tempfile::TempDir,
    events: Arc<Mutex<Vec<Event>>>,
    pub(crate) path: String,
}

impl Desk {
    pub(crate) fn new() -> Desk {
        let scratch = tempfile::tempdir().expect("scratch");
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let mut api = Api::with_dirs(
            AppDirs {
                config: scratch.path().join("config"),
                data: scratch.path().join("data"),
            },
            Arc::new(move |event| sink.lock().expect("events").push(event)),
        );
        let made = api.dispatch(Request::ProjectCreate {
            location: scratch.path().to_string_lossy().into_owned(),
            name: "Cut".to_owned(),
            video: None,
        });
        assert!(matches!(made, Response::Result(_)), "a project");
        Desk {
            path: scratch.path().join("Cut").to_string_lossy().into_owned(),
            api,
            scratch,
            events,
        }
    }

    /// What `method` answers, sent as JSON with the project's path.
    pub(crate) fn ask(&mut self, method: &str, mut params: Value) -> Result<Value, ApiError> {
        params["method"] = json!(method);
        params["path"] = json!(self.path);
        let request: Request = serde_json::from_value(params).expect("a request");
        match self.api.dispatch(request) {
            Response::Result(reply) => Ok(serde_json::to_value(reply).expect("JSON")),
            Response::Error(error) => Err(error),
        }
    }

    fn edit(&mut self, command: Value) -> String {
        let view = self
            .ask("edit.apply", json!({ "command": command }))
            .expect("edited");
        view["createdId"].as_str().unwrap_or_default().to_owned()
    }

    /// A job run to its end; its events.
    pub(crate) fn run(&mut self, method: &str, params: Value) -> Vec<Event> {
        let started = self.ask(method, params).expect("started");
        self.api.finish();
        let job = started["job"].as_str().expect("a job");
        let events = self.events.lock().expect("events");
        events
            .iter()
            .filter(|event| event.job() == job)
            .cloned()
            .collect()
    }

    /// A clip of `file` at `start`, on a lane of its own where the first
    /// is taken.
    pub(crate) fn clip(&mut self, file: &str, start: f64) -> String {
        let view = self
            .ask("media.import", json!({ "file": file }))
            .expect("imported");
        let media = match view["createdId"].as_str() {
            Some(id) => id.to_owned(),
            None => panic!("nothing imported: {view}"),
        };
        self.edit(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": start }))
    }

    /// `seconds` of a steady tone: music, as far as anyone here can tell.
    pub(crate) fn tone(&self, name: &str, seconds: usize) -> String {
        const RATE: usize = 16_000;
        let samples = (0..seconds * RATE).flat_map(|i| {
            let wave = (i as f64 * 330.0 * std::f64::consts::TAU / RATE as f64).sin();
            ((wave * 6000.0) as i16).to_le_bytes()
        });
        let bytes = (seconds * RATE * 2) as u32;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend((RATE as u32).to_le_bytes());
        wav.extend((RATE as u32 * 2).to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        wav.extend(samples);
        let file = self.scratch.path().join(name);
        std::fs::write(&file, wav).expect("written");
        file.to_string_lossy().into_owned()
    }

    fn item(&self, id: &str) -> dm::Item {
        let document = self.api.open_session(&self.path).expect("open").document();
        let id: ItemId = id.parse().expect("an id");
        document.items.get(id).expect("there").as_ref().clone()
    }

    /// A clip's volume keys: seconds into the clip, and the gain.
    fn keys(&self, id: &str) -> Vec<(f64, f64)> {
        let item = self.item(id);
        item.sound
            .volume
            .keys
            .iter()
            .map(|key| ((key.at - item.offset).display_seconds(), key.value))
            .collect()
    }
}

/// `voice.prepare` splits what `setClipVoice` asks for, once a file, and
/// the clip then plays from the two parts; stopped, it leaves none.
#[test]
fn a_voice_is_set_apart_by_a_job_that_can_be_stopped() {
    let mut desk = Desk::new();
    let one = desk.clip(VOICE, 0.0);
    let nothing = desk.run("voice.prepare", json!({}));
    assert!(
        matches!(nothing[..], [Event::VoiceDone { .. }]),
        "no clip asks: {nothing:?}"
    );
    desk.edit(json!({
        "op": "setClipVoice", "clipId": one,
        "voice": { "kind": "speech", "voice": 1.0, "background": 0.25 }
    }));
    // The same file twice is one split.
    desk.edit(json!({ "op": "splitClips", "clipIds": [one], "time": 4.0 }));

    let started = desk.ask("voice.prepare", json!({})).expect("started");
    desk.ask("voice.cancel", json!({ "job": started["job"] }))
        .expect("stopped");
    desk.api.finish();
    let status = desk
        .ask("export.status", json!({ "job": started["job"] }))
        .expect("known");
    assert_eq!(status["state"], "cancelled", "{status}");
    let gone = desk
        .ask("voice.cancel", json!({ "job": started["job"] }))
        .expect_err("over");
    assert_eq!(gone.code, ErrorCode::NotFound);
    let voiced = |desk: &Desk| -> Vec<bool> {
        desk.api
            .open_session(&desk.path)
            .expect("open")
            .flattened_clips()
            .iter()
            .map(|clip| clip.voice.is_some())
            .collect()
    };
    assert_eq!(voiced(&desk), [false, false], "whole until it is split");

    let events = desk.run("voice.prepare", json!({}));
    assert!(matches!(events.last(), Some(Event::VoiceDone { .. })));
    let fractions: Vec<f32> = events
        .iter()
        .filter_map(|event| match event {
            Event::VoiceProgress { fraction, file, .. } => {
                assert_eq!(file, VOICE);
                Some(*fraction)
            }
            _ => None,
        })
        .collect();
    assert!(fractions.is_sorted(), "one file, once: {fractions:?}");
    assert_eq!(fractions.last(), Some(&1.0));
    assert_eq!(voiced(&desk), [true, true]);
    let again = desk.run("voice.prepare", json!({}));
    assert!(matches!(again[..], [Event::VoiceDone { .. }]), "{again:?}");
}

/// An export splits what is not split yet, and mixes from the parts: both
/// turned to nothing, the file is silent.
#[test]
fn an_export_sets_the_voices_apart_first() {
    let mut desk = Desk::new();
    let clip = desk.clip(VOICE, 0.0);
    desk.edit(json!({ "op": "trimClip", "clipId": clip, "edge": "end", "delta": -8.5 }));
    let loudest = |desk: &mut Desk, name: &str| {
        let output = desk.scratch.path().join(name);
        let output = output.to_string_lossy().into_owned();
        let events = desk.run(
            "export.run",
            json!({ "output": output, "width": 64, "height": 36, "preset": "ultrafast" }),
        );
        assert!(
            matches!(events.last(), Some(Event::ExportDone { .. })),
            "{:?}",
            events.last()
        );
        let split = events
            .iter()
            .any(|event| matches!(event, Event::VoiceProgress { .. }));
        let peaks = media::peaks(&output, None, None).expect("its sound");
        (split, peaks.max.iter().copied().fold(0.0_f32, f32::max))
    };
    let (split, whole) = loudest(&mut desk, "whole.mp4");
    assert!(!split && whole > 0.05, "{split} {whole}");
    desk.edit(json!({
        "op": "setClipVoice", "clipId": clip,
        "voice": { "kind": "speech", "voice": 0.0, "background": 0.0 }
    }));
    let (split, silent) = loudest(&mut desk, "silent.mp4");
    assert!(split && silent < 0.01, "{split} {silent}");
}

/// Both shelves are listed; one on this device is laid in one step, from
/// the project's own copy; one that is not is refused, and one still on
/// its way can be stopped being waited for.
#[test]
fn a_sound_is_listed_and_laid_from_the_projects_own_copy() {
    let mut desk = Desk::new();
    let bare = desk.ask("sounds.list", json!({})).expect("a list");
    assert_eq!(bare, json!({ "listed": false, "sounds": [] }));

    let shelf = concat_host::sounds::cache_dir(desk.api.dirs());
    std::fs::create_dir_all(&shelf).expect("a folder");
    let entry = |id: &str, digest: &str| {
        json!({
            "id": id, "name": "Air whoosh", "category": "Whoosh", "file": format!("{id}.wav"),
            "duration": 2.0, "bytes": 64044, "license": "CC0-1.0", "sha256": digest.repeat(64)
        })
    };
    let manifest = json!({ "version": 1, "sounds": [entry("air", "a"), entry("far", "b")] });
    std::fs::write(shelf.join("manifest.json"), manifest.to_string()).expect("written");
    let tone = desk.tone("tone.wav", 2);
    std::fs::copy(&tone, shelf.join("aaaaaaaaaaaa-air.wav")).expect("copied");
    let mut own = concat_host::sounds::Library::open(desk.api.dirs());
    let mine = concat_host::sounds::prepare(&own.dir, Path::new(&tone)).expect("taken in");
    let mine_id = format!("mine-{}", mine.id);
    own.add(mine).expect("added");

    let listed = desk.ask("sounds.list", json!({})).expect("a list");
    assert_eq!(listed["listed"], true);
    let sounds = listed["sounds"].as_array().expect("sounds");
    let ids: Vec<&str> = sounds.iter().filter_map(|s| s["id"].as_str()).collect();
    assert_eq!(ids, ["concat-air", "concat-far", mine_id.as_str()]);
    assert!(sounds[0]["file"].is_string() && sounds[1].get("file").is_none());
    assert_eq!(sounds[2]["own"], true);

    let come = desk.run("sounds.fetch", json!({ "id": "concat-air" }));
    assert!(
        matches!(&come[..], [Event::SoundsDone { file, .. }] if file.ends_with("-air.wav")),
        "here already: {come:?}"
    );
    let far = desk
        .ask("sounds.place", json!({ "id": "concat-far", "start": 0.0 }))
        .expect_err("not here");
    assert_eq!(far.code, ErrorCode::Invalid);
    let none = desk
        .ask("sounds.fetch", json!({ "id": "concat-none" }))
        .expect_err("no such");
    assert_eq!(none.code, ErrorCode::NotFound);

    let place = |desk: &mut Desk, id: &str, start: f64| {
        let view = desk
            .ask("sounds.place", json!({ "id": id, "start": start }))
            .expect("laid");
        view["createdId"].as_str().expect("the clip").to_owned()
    };
    let count = |desk: &Desk| {
        let document = desk.api.open_session(&desk.path).expect("open").document();
        (document.media.len(), document.items.len())
    };
    let clip = place(&mut desk, "concat-air", 1.5);
    let item = desk.item(&clip);
    assert!((item.start.display_seconds() - 1.5).abs() < 1e-6);
    let file = {
        let document = desk.api.open_session(&desk.path).expect("open").document();
        let (_, media) = document.media.iter().next().expect("in the bin");
        assert_eq!(media.name, "Air whoosh.wav");
        media.path.clone()
    };
    assert!(
        Path::new(&file).starts_with(Path::new(&desk.path).join("audio")),
        "{file}"
    );
    place(&mut desk, "concat-air", 5.0);
    assert_eq!(count(&desk), (1, 2), "one copy, two clips");
    place(&mut desk, &mine_id, 8.0);
    assert_eq!(count(&desk), (2, 3));
    desk.ask("edit.undo", json!({})).expect("undone");
    assert_eq!(count(&desk), (1, 2), "the clip and its file in one step");
}

/// A file taken in is the person's own under the name it is given, and
/// goes again; Concat's own stay.
#[test]
fn a_persons_own_sound_is_kept_and_dropped() {
    let mut desk = Desk::new();
    let tone = desk.tone("1700-tone.wav", 2);
    let kept = desk
        .ask("sounds.keep", json!({ "file": tone, "name": " Hit " }))
        .expect("kept");
    let sound = &kept["sounds"][0];
    assert_eq!(
        (&sound["name"], &sound["own"]),
        (&json!("Hit"), &json!(true))
    );
    let file = sound["file"].as_str().expect("a copy").to_owned();
    assert!(Path::new(&file).is_file() && file != tone);
    let text = desk.path.clone() + "/note.txt";
    std::fs::write(&text, "no").expect("written");
    let refused = desk
        .ask("sounds.keep", json!({ "file": text }))
        .expect_err("not a sound");
    assert_eq!(refused.code, ErrorCode::Invalid);
    let left = desk
        .ask("sounds.drop", json!({ "id": sound["id"] }))
        .expect("dropped");
    assert_eq!(left["sounds"], json!([]));
    assert!(!Path::new(&file).exists() && Path::new(&tone).is_file());
    let gone = desk
        .ask("sounds.drop", json!({ "id": sound["id"] }))
        .expect_err("gone");
    assert_eq!(gone.code, ErrorCode::NotFound);
}

/// Music is turned down where a voice speaks over it, back up after, and
/// laid again at another level from the same volume.
#[test]
fn music_goes_down_under_speech_and_can_be_laid_again() {
    let mut desk = Desk::new();
    let tone = desk.tone("song.wav", 20);
    let song = desk.clip(&tone, 0.0);
    let voice = desk.clip(VOICE, 5.0);
    desk.edit(json!({ "op": "updateClip", "clipId": song, "patch": { "volume": 0.8 } }));

    let ask = json!({ "clipIds": [song] });
    let early = desk.ask("duck.lay", ask.clone()).expect_err("not heard");
    assert!(early.message.contains("duck.find"), "{early}");
    let events = desk.run("duck.find", ask.clone());
    let speech = match events.last() {
        Some(Event::DuckDone { speech, .. }) => speech.clone(),
        other => panic!("ended with {other:?}"),
    };
    let (first, last) = (speech[0].0, speech[speech.len() - 1].1);
    assert!((5.0..7.0).contains(&first), "{speech:?}");
    assert!((13.0..=15.1).contains(&last), "{speech:?}");

    desk.ask("duck.lay", ask.clone()).expect("laid");
    let keys = desk.keys(&song);
    assert!(keys.len() >= 4 && keys.len().is_multiple_of(4), "{keys:?}");
    assert!((keys[0].0 - (first - 0.3)).abs() < 0.01 && keys[0].1 == 0.8);
    assert!((keys[1].0 - first).abs() < 0.01 && (keys[1].1 - 0.2).abs() < 1e-9);
    let end = keys[keys.len() - 1];
    assert!(
        (end.0 - (last + 0.3)).abs() < 0.01 && end.1 == 0.8,
        "{end:?}"
    );

    let mut deeper = ask.clone();
    deeper["level"] = json!(0.5);
    desk.ask("duck.lay", deeper).expect("laid again");
    let again = desk.keys(&song);
    assert_eq!(again.len(), keys.len());
    assert!((again[1].1 - 0.4).abs() < 1e-9, "from 0.8, not from 0.2");
    desk.ask("edit.undo", json!({})).expect("undone");
    assert_eq!(desk.keys(&song), keys, "one step");

    // A muted voice is not heard, and neither is one moved off the music.
    desk.edit(json!({ "op": "updateClip", "clipId": voice, "patch": { "muted": true } }));
    let quiet = desk.ask("duck.lay", ask).expect_err("nobody speaks");
    assert!(quiet.message.contains("nobody"), "{quiet}");
    let wrong = desk
        .ask("duck.lay", json!({ "clipIds": [song], "level": 2.0 }))
        .expect_err("too much");
    assert_eq!(wrong.code, ErrorCode::Invalid);
}

/// What the phone's volume keys and its "detach the sound" send: both were
/// served before, and are held here.
#[test]
fn volume_is_keyed_and_a_videos_sound_detached_by_edits() {
    let mut desk = Desk::new();
    let voice = desk.clip(VOICE, 0.0);
    for (at, value) in [(0.0, 0.0), (0.5, 1.5)] {
        desk.edit(json!({
            "op": "setClipKey", "clipId": voice, "property": "volume", "at": at, "value": value
        }));
    }
    assert_eq!(desk.keys(&voice), [(0.0, 0.0), (5.0, 1.5)]);

    let media = desk.edit(json!({ "op": "addMedia", "item": {
        "path": "/nowhere/talk.mp4", "name": "talk.mp4", "kind": "video", "duration": 4.0,
        "width": 640, "height": 360, "hasAudio": true
    } }));
    let video = desk.edit(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 20.0 }));
    let sound = desk.edit(json!({ "op": "detachAudio", "clipId": video }));
    assert!(desk.item(&video).sound.muted);
    assert!(
        matches!(&desk.item(&sound).content, dm::Content::Media(cut) if cut.take == dm::Take::Sound)
    );
    desk.edit(json!({ "op": "reattachAudio", "clipId": sound }));
    assert!(!desk.item(&video).sound.muted);
}

/// A clip is as loud as it is heard: its volume counts, and what plays
/// beside it does not.
#[test]
fn a_clips_loudness_is_its_own() {
    let mut desk = Desk::new();
    let tone = desk.tone("song.wav", 3);
    let song = desk.clip(&tone, 0.0);
    desk.clip(VOICE, 0.0);
    let ask = json!({ "clipIds": [song] });
    let whole = desk.ask("clips.loudness", ask.clone()).expect("measured");
    let (lufs, peak) = (
        whole[0]["lufs"].as_f64().expect("loud"),
        whole[0]["peak"].as_f64().expect("a peak"),
    );
    // A tone of 6000 of 32768 is 14.7 dB under full scale, and one channel
    // shared out to two sides is 3 dB less on each.
    assert!((lufs + 18.4).abs() < 0.5, "{whole}");
    let shared = 6000.0 / 32768.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!((peak - shared).abs() < 0.01, "{whole}");

    desk.edit(json!({ "op": "updateClip", "clipId": song, "patch": { "volume": 0.5 } }));
    let half = desk.ask("clips.loudness", ask.clone()).expect("measured");
    let fell = lufs - half[0]["lufs"].as_f64().expect("loud");
    assert!((fell - 6.02).abs() < 0.1, "{fell}");

    desk.edit(json!({ "op": "updateClip", "clipId": song, "patch": { "volume": 0.0 } }));
    let silent = desk.ask("clips.loudness", ask).expect("measured");
    assert_eq!(silent[0]["lufs"], Value::Null, "{silent}");
    assert!(
        desk.ask("clips.loudness", json!({ "clipIds": ["999"] }))
            .is_err()
    );
}

/// Every sound effect plays at its least, as it comes and at its most, and
/// leaves something to hear; flat, the equalizer leaves a sound as loud as
/// it was.
#[test]
fn every_sound_effect_plays_from_end_to_end_of_its_knobs() {
    let mut desk = Desk::new();
    let voice = desk.clip(VOICE, 0.0);
    desk.edit(json!({ "op": "updateClip", "clipId": voice, "patch": { "duration": 3.0 } }));
    let ask = json!({ "clipIds": [voice] });
    let loud = |desk: &mut Desk| {
        desk.ask("clips.loudness", ask.clone())
            .map(|heard| heard[0]["lufs"].as_f64())
    };
    let plain = loud(&mut desk).expect("measured").expect("loud");
    let packages = desk
        .ask("catalogue.list", json!({ "kind": "audio" }))
        .expect("listed");
    let ours = packages.as_array().expect("a list").iter().filter(|one| {
        one["id"]
            .as_str()
            .is_some_and(|id| id.starts_with("overflow."))
    });
    let mut count = 0;
    for package in ours {
        for end in ["min", "default", "max"] {
            let params: serde_json::Map<String, Value> = package["params"]
                .as_array()
                .expect("knobs")
                .iter()
                .map(|knob| {
                    (
                        knob["key"].as_str().expect("a key").to_owned(),
                        knob[end].clone(),
                    )
                })
                .collect();
            desk.edit(
                json!({ "op": "updateClip", "clipId": voice, "patch": { "filters": [
                { "id": package["id"], "params": params, "enabled": true }
            ] } }),
            );
            let heard = loud(&mut desk);
            let heard = heard.unwrap_or_else(|why| panic!("{} at {end}: {why}", package["id"]));
            eprintln!("{} at {end}: {heard:?}, plain {plain:.1}", package["id"]);
            // A gate shut as far as it goes may leave nothing.
            if package["id"] != "overflow.gate" {
                assert!(
                    heard.is_some_and(|lufs| lufs > -60.0),
                    "{} at {end}: {heard:?}",
                    package["id"]
                );
            }
            if package["id"] == "overflow.equalizer" && end == "default" {
                assert!((heard.expect("loud") - plain).abs() < 0.2, "{heard:?}");
            }
        }
        count += 1;
    }
    assert_eq!(count, 9);
}
