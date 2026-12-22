// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! An edit asked for in words: the request and what is on the timeline go
//! to the service the person connected with their own key, which answers
//! with a list of the app's own actions, and only those are done. It never
//! sees the footage and never runs code.
//!
//! A key is held by the system's store for secrets, is sent to its own
//! service and nowhere else, and is never logged. Everything here that
//! touches a store or a network is for a worker.

use std::time::Duration;

use concat_host::account::Store;
use serde_json::{Value, json};

use crate::i18n::{t, tf};

/// Who a request may go to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Provider {
    #[default]
    Claude,
    OpenAi,
    Gemini,
    /// Any service that speaks OpenAI's way: OpenRouter, Groq, DeepSeek,
    /// one of the team's own.
    Other,
}

/// The address the last of them starts at.
pub const ADDRESS: &str = "https://openrouter.ai/api/v1";

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::Claude,
        Provider::OpenAi,
        Provider::Gemini,
        Provider::Other,
    ];

    /// What the settings know it by.
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::OpenAi => "openai",
            Provider::Gemini => "gemini",
            Provider::Other => "other",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::OpenAi => "ChatGPT",
            Provider::Gemini => "Gemini",
            Provider::Other => "OpenAI API",
        }
    }

    /// The page a key is made on.
    pub fn site(self) -> &'static str {
        match self {
            Provider::Claude => "https://console.anthropic.com/settings/keys",
            Provider::OpenAi => "https://platform.openai.com/api-keys",
            Provider::Gemini => "https://aistudio.google.com/apikey",
            Provider::Other => "",
        }
    }

    /// The models named before the service has said what it has.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            Provider::Claude => &["claude-haiku-5-5", "claude-sonnet-5-6", "claude-opus-5-6"],
            Provider::OpenAi => &["gpt-6.1-terra", "gpt-6-luna", "gpt-6.2-sol"],
            Provider::Gemini => &["gemini-3.8-flash"],
            Provider::Other => &[],
        }
    }

    fn store(self, dirs: &concat_host::AppDirs) -> Store {
        Store::named(
            dirs,
            match self {
                Provider::Claude => "media.zykhor.overflow.ai.claude",
                Provider::OpenAi => "media.zykhor.overflow.ai.openai",
                Provider::Gemini => "media.zykhor.overflow.ai.gemini",
                Provider::Other => "media.zykhor.overflow.ai.other",
            },
        )
    }
}

/// Which services have a key, in the order of [`Provider::ALL`].
pub fn connected(dirs: &concat_host::AppDirs) -> [bool; 4] {
    Provider::ALL.map(|one| one.store(dirs).load().is_some())
}

/// Keeps a key.
pub fn keep(dirs: &concat_host::AppDirs, of: Provider, key: &str) -> Result<(), String> {
    of.store(dirs).save(key.trim())
}

/// Forgets a key.
pub fn forget(dirs: &concat_host::AppDirs, of: Provider) {
    of.store(dirs).forget();
}

fn key(dirs: &concat_host::AppDirs, of: Provider) -> Result<String, String> {
    of.store(dirs)
        .load()
        .ok_or_else(|| tf("phoneAi.noKey", &[&of.title()]))
}

/// What came back: the tool's input when it was called, and what was said
/// beside it.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub call: Option<Value>,
    pub words: String,
}

fn secure(address: &str) -> Result<String, String> {
    let address = address.trim().trim_end_matches('/');
    if address.starts_with("https://") {
        Ok(address.to_owned())
    } else {
        Err(t("phoneAi.needHttps"))
    }
}

fn words(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

fn rows<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value[name].as_array().map_or(&[], Vec::as_slice)
}

/// Asks the service what models the key may use: also how a key is tried.
pub fn check(
    dirs: &concat_host::AppDirs,
    of: Provider,
    address: &str,
) -> Result<Vec<String>, String> {
    let key = key(dirs, of)?;
    let mut names: Vec<String> = match of {
        Provider::Claude => {
            let all = call(
                of,
                "https://api.anthropic.com/v1/models?limit=100",
                &key,
                None,
            )?;
            rows(&all, "data")
                .iter()
                .map(|one| words(one, "id"))
                .collect()
        }
        Provider::OpenAi => {
            let all = call(of, "https://api.openai.com/v1/models", &key, None)?;
            let mut held: Vec<&Value> = rows(&all, "data").iter().collect();
            held.sort_by_key(|one| std::cmp::Reverse(one["created"].as_i64()));
            held.iter()
                .map(|one| words(one, "id"))
                .filter(|name| {
                    const NOT_TALK: [&str; 7] = [
                        "audio",
                        "image",
                        "realtime",
                        "transcribe",
                        "tts",
                        "search",
                        "codex",
                    ];
                    name.starts_with("gpt-") && !NOT_TALK.iter().any(|no| name.contains(no))
                })
                .collect()
        }
        Provider::Gemini => {
            let at = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=200";
            let all = call(of, at, &key, None)?;
            rows(&all, "models")
                .iter()
                .filter(|one| {
                    rows(one, "supportedGenerationMethods")
                        .iter()
                        .any(|way| way == "generateContent")
                })
                .map(|one| words(one, "name").trim_start_matches("models/").to_owned())
                .filter(|name| name.starts_with("gemini"))
                .collect()
        }
        Provider::Other => {
            let all = call(of, &format!("{}/models", secure(address)?), &key, None)?;
            rows(&all, "data")
                .iter()
                .map(|one| words(one, "id"))
                .collect()
        }
    };
    names.retain(|name| !name.is_empty());
    names.truncate(120);
    Ok(names)
}

/// The body of a question for `of`, with one tool to answer it with.
fn question(of: Provider, model: &str, system: &str, asked: &str) -> Value {
    let about = "Carries out actions in the editor, in order.";
    match of {
        Provider::Claude => json!({
            "model": model, "max_tokens": 8000, "system": system,
            "tools": [{"name": "edit", "description": about, "input_schema": input()}],
            "messages": [{"role": "user", "content": asked}],
        }),
        Provider::Gemini => json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": [{"role": "user", "parts": [{"text": asked}]}],
            "tools": [{"functionDeclarations": [
                {"name": "edit", "description": about, "parameters": input()}
            ]}],
        }),
        Provider::OpenAi | Provider::Other => {
            let mut body = json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": asked},
                ],
                "tools": [{"type": "function", "function": {
                    "name": "edit", "description": about, "parameters": input(),
                }}],
            });
            // The small one calls a tool here only when it does not think
            // first.
            if of == Provider::OpenAi && model.starts_with("gpt-6-luna") {
                body["reasoning_effort"] = json!("none");
            }
            body
        }
    }
}

/// What a service's reply says.
fn answer(of: Provider, reply: &Value) -> Answer {
    let said = |parts: &[Value], keep: &dyn Fn(&Value) -> bool| {
        let lines: Vec<String> = parts
            .iter()
            .filter(|part| keep(part))
            .map(|part| words(part, "text"))
            .filter(|text| !text.is_empty())
            .collect();
        lines.join("\n").trim().to_owned()
    };
    match of {
        Provider::Claude => {
            let content = rows(reply, "content");
            Answer {
                call: content
                    .iter()
                    .find(|part| part["type"] == "tool_use")
                    .map(|part| part["input"].clone()),
                words: said(content, &|part| part["type"] == "text"),
            }
        }
        Provider::Gemini => {
            let parts = rows(&reply["candidates"][0]["content"], "parts");
            Answer {
                call: parts
                    .iter()
                    .map(|part| &part["functionCall"]["args"])
                    .find(|args| args.is_object())
                    .cloned(),
                words: said(parts, &|part| part["thought"] != true),
            }
        }
        Provider::OpenAi | Provider::Other => {
            let message = &reply["choices"][0]["message"];
            Answer {
                call: message["tool_calls"][0]["function"]["arguments"]
                    .as_str()
                    .and_then(|text| serde_json::from_str(text).ok()),
                words: words(message, "content").trim().to_owned(),
            }
        }
    }
}

/// One question, answered with the edit tool or in words.
pub fn ask(
    dirs: &concat_host::AppDirs,
    of: Provider,
    model: &str,
    address: &str,
    system: &str,
    asked: &str,
) -> Result<Answer, String> {
    let key = key(dirs, of)?;
    if model.is_empty() {
        return Err(t("phoneAi.pickModel"));
    }
    let at = match of {
        Provider::Claude => "https://api.anthropic.com/v1/messages".to_owned(),
        Provider::OpenAi => "https://api.openai.com/v1/chat/completions".to_owned(),
        Provider::Gemini => format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
        ),
        Provider::Other => format!("{}/chat/completions", secure(address)?),
    };
    let body = question(of, model, system, asked).to_string();
    Ok(answer(of, &call(of, &at, &key, Some(&body))?))
}

/// One request, and its answer or words for the person.
fn call(of: Provider, address: &str, key: &str, body: Option<&str>) -> Result<Value, String> {
    let bearer = format!("Bearer {key}");
    let headers: Vec<(&str, &str)> = match of {
        Provider::Claude => vec![("x-api-key", key), ("anthropic-version", "2023-06-01")],
        Provider::Gemini => vec![("x-goog-api-key", key)],
        Provider::OpenAi | Provider::Other => vec![("Authorization", &bearer)],
    };
    let sent = concat_host::net::keyed(
        address,
        Duration::from_secs(20),
        Duration::from_secs(120),
        &headers,
        body,
    );
    // Said without ureq's own words: they name the address, and one of a
    // service like this has carried a key in it before.
    let (status, text) = match sent {
        Ok(response) if response.status() < 300 => {
            let text = response
                .into_string()
                .map_err(|_| tf("phoneAi.offline", &[&of.title()]))?;
            return serde_json::from_str(&text)
                .map_err(|_| tf("phoneAi.failed", &[&of.title(), &"200"]));
        }
        Ok(response) => (response.status(), String::new()),
        Err(failure) => match concat_host::net::status_of(*failure) {
            Some(said) => said,
            None => return Err(tf("phoneAi.offline", &[&of.title()])),
        },
    };
    log::warn!("overflow: a request to {} was answered {status}", of.id());
    Err(refusal(of, status, &text))
}

/// A status that is not a yes, in words for the person.
fn refusal(of: Provider, status: u16, body: &str) -> String {
    let why: String = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|body| {
            Some(
                body["error"]["message"]
                    .as_str()?
                    .chars()
                    .take(300)
                    .collect(),
            )
        })
        .unwrap_or_default();
    match status {
        401 | 403 => tf("phoneAi.badKey", &[&of.title()]),
        400 if why.contains("API key") => tf("phoneAi.badKey", &[&of.title()]),
        429 => t("phoneAi.tooMany"),
        _ => {
            let said = tf("phoneAi.failed", &[&of.title(), &status.to_string()]);
            if why.is_empty() {
                said
            } else {
                format!("{said} {why}")
            }
        }
    }
}

/// The edit tool's input, as a JSON schema.
fn input() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    let number = |about: &str| json!({"type": "number", "description": about});
    let yes = |about: &str| json!({"type": "boolean", "description": about});
    let one =
        |of: &[&str], about: &str| json!({"type": "string", "description": about, "enum": of});
    let names =
        |about: &str| json!({"type": "array", "items": {"type": "string"}, "description": about});
    let paces: Vec<&str> = super::PACES.iter().map(|(name, _)| *name).collect();
    let behind: Vec<&str> = super::BEHIND.iter().map(|(name, _)| *name).collect();
    let mut what = json!({
        "do": one(&["beat_edit", "add_effect", "add_preset", "add_transition", "colour", "cutout", "clear_effects", "speed", "time_remap", "reverse_remap", "reverse", "smooth_slow_motion"], "The action."),
        "scope": one(&["selected", "all"], "Which clips, for add_effect, add_preset, add_transition, colour, cutout, clear_effects, speed and time_remap. all when left out."),
        "style": text("beat_edit: a style's name to start from."),
        "pace": one(&paces, "beat_edit: how often the picture changes; half is twice a beat."),
        "velocity": number("beat_edit: how strong the speed ramps are, 0 to 100."),
        "strength": number("beat_edit: how strong the hits are, 0 to 150; 100 is the style's own."),
        "density": number("beat_edit: how many of the ordinary beats get a hit, 0 to 100."),
        "length": number("beat_edit: seconds the whole edit is to be; 0 for the whole song."),
        "hits": names("beat_edit: hits for the ordinary beats."),
        "strong_hits": names("beat_edit: hits for the strong beats."),
        "transitions": names("beat_edit: transitions for some strong beats."),
        "look": names("beat_edit: effects on the whole edit."),
        "calm_before_drop": yes("beat_edit: fewer cuts and light hits before the drop."),
        "start_near_drop": yes("beat_edit, with a length: start the song so the drop is in the edit."),
        "shuffle": yes("beat_edit: pick other moments than last time."),
    });
    let more = json!({
        "id": text("add_effect, add_preset and add_transition: the exact id."),
        "layer": yes("add_preset: on a layer over everything instead of on the clips."),
        "exposure": number("colour: -3 to 3."),
        "contrast": number("colour: -100 to 100, as are saturation, highlights, shadows and warmth."),
        "saturation": number("colour."),
        "highlights": number("colour."),
        "shadows": number("colour."),
        "warmth": number("colour: plus is warmer."),
        "sharpen": number("colour: 0 to 100, as are fade and vignette."),
        "fade": number("colour."),
        "vignette": number("colour."),
        "subject": one(&["person", "object"], "cutout: what is cut out."),
        "cutout_look": text("cutout: what the character wears."),
        "behind": one(&behind, "cutout: what is done to the background."),
        "amount": number("add_effect: how much, usually 0 to 100."),
        "seconds": number("add_transition: how long."),
        "value": number("speed: 1 is normal, 0.5 half."),
        "graph": json!({"type": "integer", "description": "time_remap: one of the speed graphs, 1 to 5."}),
        "points": json!({
            "type": "array",
            "description": "time_remap: a graph of its own instead, 2 to 9 points in order.",
            "items": {"type": "object", "required": ["at", "speed"], "properties": {
                "at": number("Share of the clip, 0 to 1."),
                "speed": number("Speed there, 0.1 to 10."),
            }},
        }),
    });
    if let (Some(what), Value::Object(more)) = (what.as_object_mut(), more) {
        what.extend(more);
    }
    json!({
        "type": "object", "required": ["say", "actions"],
        "properties": {
            "say": text("One or two short sentences for the person, in their language."),
            "actions": {"type": "array", "items": {
                "type": "object", "required": ["do"], "properties": what,
            }},
        },
    })
}

/// What the service is told it is, and everything it may name.
pub fn system() -> String {
    use concat_effects::Catalogue;
    use concat_effects::manifest::Kind;
    let named = |kind: Kind| {
        Catalogue::builtin()
            .of_kind(kind)
            .map(|package| format!("{} ({})", package.id(), package.manifest.effect.name))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let styles: Vec<&str> = super::styles()
        .iter()
        .map(|one| one.name.as_str())
        .collect();
    let presets: Vec<String> = super::presets()
        .iter()
        .map(|one| format!("{} ({}, {})", one.id, one.name, one.category))
        .collect();
    let cutouts: Vec<&str> = super::presets()
        .iter()
        .filter(|one| one.category == "Cutout")
        .map(|one| one.id.as_str())
        .collect();
    let behind: Vec<&str> = super::BEHIND.iter().map(|(name, _)| *name).collect();
    format!(
        "You are the hands of OverFlow, a video editor for fast velocity, glitch and brainrot edits. \
         Turn the person's request into the app's own actions with the edit tool: call it once, with every action in order. \
         Do only what was asked. Pass a field only when it matters; a beat_edit keeps the current settings for what you leave out. \
         A whole montage to the music is one beat_edit, which needs a song on the timeline. \
         If the app cannot do something, say so in `say` and do the rest. `say` is one or two short sentences in the person's language about what you did.\n\n\
         Styles for beat_edit: {}.\nHits: {}.\nTransitions for beat_edit: {}.\nLooks: {}.\n\
         Speed graphs: 1 fast to slow, 2 slow to fast, 3 fast-slow-fast (velocity), 4 slow-fast-slow, 5 even.\n\n\
         Every effect by id, for add_effect: {}.\n\n\
         Presets by id, several effects at once, for add_preset: {}.\n\n\
         cutout puts the character on a layer of its own; its cutout_look is one of: {}; behind is one of: {}.\n\n\
         Every transition by id, for add_transition: {}.",
        styles.join(", "),
        super::HITS.join(", "),
        super::TRANSITIONS.join(", "),
        super::LOOKS.join(", "),
        named(Kind::Effect),
        presets.join("; "),
        cutouts.join(", "),
        behind.join(", "),
        named(Kind::Transition),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_service_is_asked_its_own_way_and_read_its_own_way() {
        let call = json!({"say": "ok", "actions": []});
        let replies = [
            json!({"content": [{"type": "text", "text": "hm"}, {"type": "tool_use", "input": call}]}),
            json!({"choices": [{"message": {"content": "hm", "tool_calls": [
                {"function": {"arguments": call.to_string()}}
            ]}}]}),
            json!({"candidates": [{"content": {"parts": [
                {"text": "secret", "thought": true}, {"text": "hm"}, {"functionCall": {"args": call}}
            ]}}]}),
            json!({"choices": [{"message": {"content": "hm", "tool_calls": [
                {"function": {"arguments": call.to_string()}}
            ]}}]}),
        ];
        for (of, reply) in Provider::ALL.into_iter().zip(replies) {
            let read = answer(of, &reply);
            assert_eq!(read.call.as_ref(), Some(&call), "{}", of.id());
            assert_eq!(read.words, "hm", "{}", of.id());
            assert!(question(of, "m", "s", "q")["tools"].is_array());
        }
        let small = question(Provider::OpenAi, "gpt-6-luna", "", "");
        assert_eq!(small["reasoning_effort"], "none");
        // A reply with nothing in it is no call and no words.
        for of in Provider::ALL {
            let read = answer(of, &json!({}));
            assert!(read.call.is_none() && read.words.is_empty());
        }
    }

    #[test]
    fn a_key_goes_only_to_a_secure_address() {
        assert!(secure("http://example.com/v1").is_err());
        assert_eq!(
            secure(" https://example.com/v1/ ").as_deref(),
            Ok("https://example.com/v1")
        );
    }

    #[test]
    fn it_is_told_every_effect_there_is() {
        let told = system();
        for id in [
            "overflow.shake-in",
            "overflow.smash-cut",
            "shake-velocity-classic",
        ] {
            assert!(told.contains(id), "{id}");
        }
    }
}
