// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The transcript through the requests a front end sends. The words are put
//! where a recogniser's are kept, so no model is needed.

use concat_footage::sound::Sound;
use concat_footage::store::{Key, Store};
use concat_footage::words::{Said, Word};
use serde_json::{Value, json};

use super::sound_tests::Desk;
use super::*;

const MODEL: &str = "base";
const TEXT: &str = "Сегодня мы эээ пойдём в в лес _ _ _ _ а потом домой";

/// Ten seconds on the timeline with [`TEXT`] said in them, a word every
/// half second from the first, and captions of it. A `_` is quiet.
fn talk() -> (Desk, String) {
    let mut desk = Desk::new();
    let file = desk.tone("talk.wav", 10);
    let words: Vec<Word> = TEXT
        .split(' ')
        .enumerate()
        .filter(|(_, text)| *text != "_")
        .map(|(index, text)| Word {
            start: 1.0 + index as f64 * 0.5,
            end: 1.4 + index as f64 * 0.5,
            text: text.into(),
            confidence: 1.0,
            keyword: false,
        })
        .collect();
    let mut levels = vec![-60; 1000];
    for word in &words {
        let at = |seconds: f64| (seconds * 100.0).round() as usize;
        levels[at(word.start)..at(word.end)].fill(-20);
    }
    let store = Store::open(&desk.api.dirs);
    let key = Key::of(Path::new(&file)).expect("a key");
    store.put(
        &key,
        "0",
        &Sound {
            seconds: 10.0,
            levels,
            speech: words.iter().map(|word| (word.start, word.end)).collect(),
        },
    );
    let clip = desk.clip(&file, 0.0);
    let segment = json!({
        "start": 1.0, "end": 9.0, "text": TEXT.replace(" _", ""),
        "words": words
            .iter()
            .map(|word| json!({ "start": word.start, "end": word.end, "text": word.text }))
            .collect::<Vec<_>>(),
    });
    store.put(
        &key,
        &format!("0-{MODEL}-ru"),
        &Said {
            heard: vec![(0.0, 10.0)],
            words,
            exact: false,
        },
    );
    desk.ask(
        "captions.place",
        json!({ "clipId": clip, "segments": [segment], "layout": { "wordsPerLine": 4, "lines": 1 } }),
    )
    .expect("captions");
    (desk, clip)
}

fn read(desk: &mut Desk) -> Value {
    desk.ask(
        "transcript.get",
        json!({ "model": MODEL, "language": "ru" }),
    )
    .expect("the text")
}

fn cut(desk: &mut Desk, cut: Value) -> Result<Value, ApiError> {
    desk.ask(
        "transcript.cut",
        json!({ "model": MODEL, "language": "ru", "cut": cut }),
    )
}

/// The text with a pause as `_`, line by line.
fn text(page: &Value) -> Vec<String> {
    let piece = |piece: &Value| match piece["kind"].as_str() {
        Some("pause") => "_".to_owned(),
        _ => piece["text"].as_str().unwrap_or_default().to_owned(),
    };
    let line = |line: &Value| {
        let pieces: Vec<String> = line["pieces"]
            .as_array()
            .expect("pieces")
            .iter()
            .map(piece)
            .collect();
        pieces.join(" ")
    };
    page["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(line)
        .collect()
}

/// The names of the pieces from the word `from` to the word `to`.
fn names(page: &Value, from: &str, to: &str) -> Vec<Value> {
    let pieces: Vec<&Value> = page["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .flat_map(|line| line["pieces"].as_array().expect("pieces"))
        .collect();
    let at = |text: &str| {
        pieces
            .iter()
            .position(|piece| piece["text"] == text)
            .expect("said")
    };
    pieces[at(from)..=at(to)]
        .iter()
        .map(|piece| piece["id"].clone())
        .collect()
}

fn captions(desk: &mut Desk) -> String {
    let list = desk.ask("captions.list", json!({})).expect("captions");
    let texts: Vec<&str> = list
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|caption| caption["text"].as_str())
        .collect();
    texts.join(" ")
}

fn length(desk: &Desk) -> f64 {
    let document = desk.api.open_session(&desk.path).expect("open").document();
    document.showing_end().display_seconds()
}

#[test]
fn the_text_is_read_with_its_pauses_and_fillers() {
    let (mut desk, _) = talk();
    let page = read(&mut desk);
    assert_eq!(
        text(&page),
        ["_ Сегодня мы эээ пойдём в в лес _", "а потом домой _"]
    );
    assert_eq!(page["pauses"]["count"], 3);
    assert_eq!(page["pauseSpans"].as_array().map(Vec::len), Some(3));
    assert_eq!(page["fillers"]["hesitation"]["count"], 1);
    assert_eq!(page["fillers"]["repeat"]["count"], 1);
    assert_eq!(page["fillers"]["phrase"]["count"], 0);
    assert_eq!(page["soundKnown"], true);
    assert_eq!(page["unheard"], 0.0);
    assert_eq!(page["exact"], false);
}

/// A phrase struck goes from the video, the captions and the text, and one
/// undo brings all of it back.
#[test]
fn a_phrase_goes_with_its_video_in_one_step() {
    let (mut desk, _) = talk();
    let page = read(&mut desk);
    let said = captions(&mut desk);
    let gone = names(&page, "а", "потом");
    let answer = cut(&mut desk, json!({ "ids": gone })).expect("cut");
    assert_eq!(answer["removed"]["count"], 1);
    let removed = answer["removed"]["seconds"].as_f64().expect("seconds");
    assert!((0.8..3.2).contains(&removed), "{removed}");
    assert!((length(&desk) - (10.0 - removed)).abs() < 1e-3);
    assert!(captions(&mut desk).ends_with("лес домой"), "{said}");
    let after = read(&mut desk);
    assert!(text(&after).join(" ").contains("домой"));
    assert!(!text(&after).join(" ").contains("потом"));
    // The page read before it is of another text now.
    let stale = cut(&mut desk, json!({ "ids": names(&page, "домой", "домой") }));
    assert!(stale.expect_err("stale").message.contains("transcript.get"));

    desk.ask("edit.undo", json!({})).expect("undone");
    assert_eq!(captions(&mut desk), said);
    assert_eq!(read(&mut desk), page);
}

#[test]
fn pauses_and_fillers_go_together_in_one_step() {
    let (mut desk, _) = talk();
    let page = read(&mut desk);
    let answer = cut(
        &mut desk,
        json!({ "pauses": true, "fillers": ["hesitation", "repeat"] }),
    )
    .expect("cut");
    let after = read(&mut desk);
    assert_eq!(text(&after), ["Сегодня мы пойдём в лес а потом домой"]);
    let removed = answer["removed"]["seconds"].as_f64().expect("seconds");
    assert!((length(&desk) - (10.0 - removed)).abs() < 1e-3);
    let nothing = cut(&mut desk, json!({ "pauses": true }));
    assert!(nothing.expect_err("none left").message.contains("nothing"));
    desk.ask("edit.undo", json!({})).expect("undone");
    assert_eq!(read(&mut desk), page);

    // One pause picked by itself, and a pause's length asked for.
    let first = page["lines"][0]["pieces"][0]["id"].clone();
    let answer = cut(&mut desk, json!({ "ids": [first] })).expect("cut");
    assert_eq!(answer["removed"]["count"], 1);
    desk.ask("edit.undo", json!({})).expect("undone");
    let long = desk
        .ask(
            "transcript.get",
            json!({ "model": MODEL, "language": "ru", "pause": { "shortest": 1.5 } }),
        )
        .expect("the text");
    assert_eq!(long["pauses"]["count"], 2, "all but the one before a word");
}

/// Pauses need no model: the voice detector hears a real voice.
#[test]
fn pauses_are_found_with_no_words_heard() {
    let mut desk = Desk::new();
    desk.clip(super::sound_tests::VOICE, 0.0);
    let page = desk.ask("transcript.get", json!({})).expect("a page");
    assert_eq!(page["soundKnown"], false);
    let early = desk.ask("transcript.cut", json!({ "cut": { "pauses": true } }));
    assert!(
        early
            .expect_err("not heard")
            .message
            .contains("transcript.find")
    );

    let events = desk.run("transcript.find", json!({}));
    assert!(
        matches!(events.last(), Some(Event::TranscriptDone { .. })),
        "{events:?}"
    );
    let page = desk.ask("transcript.get", json!({})).expect("a page");
    assert_eq!(page["soundKnown"], true);
    assert!(page["unheard"].as_f64().expect("seconds") > 1.0);
    let short = json!({ "shortest": 0.2, "keep": 0.05 });
    let page = desk
        .ask("transcript.get", json!({ "pause": short }))
        .expect("a page");
    let pauses = page["pauses"]["count"].as_u64().expect("a count");
    assert!(pauses > 0, "{page}");
    let before = length(&desk);
    let answer = desk
        .ask(
            "transcript.cut",
            json!({ "pause": short, "cut": { "pauses": true } }),
        )
        .expect("cut");
    assert_eq!(answer["removed"]["count"], pauses);
    assert!(length(&desk) < before);

    // Words are asked for apart, and say so.
    let words = desk.ask(
        "transcript.cut",
        json!({ "cut": { "fillers": ["repeat"] } }),
    );
    assert!(words.expect_err("no words").message.contains("model"));
    let events = desk.run("transcript.find", json!({ "model": MODEL }));
    let Some(Event::TranscriptFailed { error, .. }) = events.last() else {
        panic!("a model nobody downloaded: {events:?}");
    };
    assert!(error.message.contains("not downloaded"), "{error}");
}

#[test]
fn an_empty_timeline_and_a_job_that_is_over_are_refused() {
    let mut desk = Desk::new();
    let nothing = desk.ask("transcript.find", json!({}));
    assert!(nothing.expect_err("no sound").message.contains("sound"));
    let over = desk.ask("transcript.cancel", json!({ "job": "j9" }));
    assert_eq!(over.expect_err("no job").code, ErrorCode::NotFound);
}

/// A keyword and its colour are one edit, on every caption of the lane, and
/// the rest of each caption's look stays.
#[test]
fn keywords_take_a_colour_in_one_step() {
    let (mut desk, _) = talk();
    let before = desk.ask("captions.list", json!({})).expect("captions");
    assert!(before[0].get("keywordColor").is_none(), "{before}");
    let id = before[0]["id"].clone();
    desk.ask(
        "captions.edit",
        json!({ "edits": [
            { "op": "setKeywordColor", "color": "#ffd400" },
            { "op": "setKeyword", "id": id, "word": 1, "on": true },
        ] }),
    )
    .expect("edited");
    let after = desk.ask("captions.list", json!({})).expect("captions");
    assert_eq!(after[0]["words"][1]["keyword"], true);
    for caption in after.as_array().expect("a list") {
        let color = caption["keywordColor"].as_str().expect("a colour");
        assert!(color.starts_with("#ffd400"), "{color}");
    }
    desk.ask("edit.undo", json!({})).expect("undone");
    assert_eq!(desk.ask("captions.list", json!({})).expect("list"), before);

    let edit = |color: Value| json!({ "edits": [{ "op": "setKeywordColor", "color": color }] });
    desk.ask("captions.edit", edit(json!("#ffd400")))
        .expect("edited");
    desk.ask("captions.edit", edit(Value::Null))
        .expect("taken off");
    assert_eq!(desk.ask("captions.list", json!({})).expect("list"), before);
    let refused = desk.ask("captions.edit", edit(json!("yellow-ish")));
    assert!(refused.expect_err("no colour").message.contains("colour"));
}
