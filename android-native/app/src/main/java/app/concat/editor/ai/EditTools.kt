// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import org.json.JSONArray
import org.json.JSONObject

/** Something a service may call: one that only reads is answered and asked on, the last one is the answer. */
class AiTool(val name: String, val about: String, val input: JSONObject?)

/**
 * What a service is given to work with: looks at the edit, which only read,
 * and one tool that carries out the app's own actions. Nothing here knows
 * Android, so `android-native/localcheck` tries a model against the very
 * same tools on a computer.
 */
object EditTools {
    /** What can be done to the background of a cutout: Cutout.kt's list, by id. */
    val BEHIND = listOf("none", "blur", "grey", "dark", "rush", "glitch", "red")

    private fun kind(type: String, about: String) = JSONObject().put("type", type).put("description", about)
    private fun names(about: String) = JSONObject().put("type", "array").put("items", JSONObject().put("type", "string")).put("description", about)
    private fun one(of: List<String>, about: String) = kind("string", about).put("enum", JSONArray(of))

    const val CHECK = "check_project"

    /** The engine's own actions by name (`bridge.run`). */
    val BRIDGE = listOf(
        "move_clip", "trim_clip", "split_clip", "remove_clips", "set_speed", "set_transform", "set_keys", "move_key", "remove_keys", "add_effect", "set_effect", "remove_effect",
        "move_effect", "set_effect_keys", "shake", "head_bump", "remove_head_bump", "add_transition", "duplicate_over", "cutout_in", "face_zoom", "motion_blur", "reframe", "add_text", "mixtape", "football", "attach", "attach_effect",
        "repeat_edit", "live_photo", "clones", "collage", "doodle",
    )
    val HEAD_BUMPS = listOf("side_to_side", "aggressive_mixtape", "bass_impact", "hard_head_bump", "soft_head_bob", "smooth_bounce", "anime_head_bump")
    val SHAKES = listOf("mixtape_hard", "aggressive_shake", "smooth_ae", "phonk_impact", "velocity_shake", "anime_amv", "brainrot_chaos", "handheld_camera", "bass_hit", "micro_jitter")
    private const val RUN_WORDS = "Does exact edits now, in the timeline's seconds, together as one step to undo, and says how each went; read that and put right what failed. For particular clips, keys, effects' knobs and order, shakes by name, head bumps and the mixtape and football styles; for looks on everything the edit tool is simpler."

    /** What it may look at first. Each only reads. */
    val LOOKS: List<AiTool> = run {
        fun by(id: String) = JSONObject().put("type", "object").put("required", JSONArray(listOf("id"))).put("properties", JSONObject().put("id", kind("string", id)))
        val clip = by("The clip's id, from the timeline.")
        listOf(
            AiTool("get_project_timeline", "The timeline: frame, lanes and every clip in time order with its id, place, speed, effects and which properties are keyed, all in seconds. Start here when the request is about particular clips.", null),
            AiTool("get_track_details", "One lane and its clips.", by("The track's id, from the timeline.")),
            AiTool("get_clip_properties", "One clip whole: place, footage, the stretch of its file it shows, speed along it, crop, masks.", clip),
            AiTool("get_clip_keyframes", "One clip's keyframes by property, in the timeline's seconds.", clip),
            AiTool("get_audio_beat_map", "A song clip's tempo, drop and beats with their force, in the timeline's seconds, once it has been listened to.", clip),
            AiTool("get_scene_analysis", "Where the footage of a clip changes shot by itself, once it has been watched.", clip),
            AiTool("get_motion_analysis", "How much moves in a clip along its length and where most, once it has been watched.", clip),
            AiTool("get_effect_stack", "One clip's effects in order with every knob's value.", clip),
            AiTool(CHECK, "What is wrong with the edit by the app's own check: cuts off the beat, black gaps, flashes of another shot, choppy slow motion and the like, numbered, with those the app can put right.", null),
        )
    }

    const val LISTEN = "listen_to_song"
    const val HEADS = "find_heads"
    const val WATCH = "watch_video"
    const val FOLLOW = "follow"
    const val SPEECH = "read_speech"
    const val SOUNDS = "get_sounds"
    const val FRAMES = "see_frames"

    /** Frames of one look, and of one request, at most. */
    const val FRAMES_AT_ONCE = 4
    const val FRAMES_IN_ALL = 12

    /** The one look that sends pictures: offered only to a service the person let see them. */
    val SEE = AiTool(
        FRAMES, "Pictures of the edit as it is now, at up to $FRAMES_AT_ONCE moments. For what the numbers do not say: what is shown, where something is, whether words cover a face, how the colours are. Costs the person money, so only when it matters.",
        JSONObject().put("type", "object").put("required", JSONArray(listOf("times"))).put(
            "properties", JSONObject().put("times", JSONObject().put("type", "array").put("items", JSONObject().put("type", "number")).put("description", "The timeline's seconds.")),
        ),
    )
    const val RUN = "run_actions"

    /** What it may do to the edit while it is still at it: each says how it went, so it can put right what did not. */
    val HANDS: List<AiTool> = listOf(
        AiTool(LISTEN, "Listens to the song on the timeline and watches the videos: its tempo, drop and beats, and where something happens in the footage. Needed once before a head_bump, a mixtape or a football edit; may take a minute.", null),
        AiTool(HEADS, "Looks through a video or a picture for whose head is where. Needed once for a video before head_bump or reframe. None found is an answer: then a head_bump needs a place.", JSONObject().put("type", "object").put("required", JSONArray(listOf("clip"))).put("properties", JSONObject().put("clip", kind("string", "The clip's id.")))),
        AiTool(WATCH, "Watches a video for where its shots change. Needed once for the pattern before repeat_edit.", JSONObject().put("type", "object").put("required", JSONArray(listOf("clip"))).put("properties", JSONObject().put("clip", kind("string", "The video's id.")))),
        AiTool(
            FOLLOW, "Follows a head or a spot through a video and says where it goes, as shares of the frame. Needed before attach and attach_effect, which take the track it names. May take a minute.",
            JSONObject().put("type", "object").put("required", JSONArray(listOf("clip", "what"))).put(
                "properties",
                JSONObject().put("clip", kind("string", "The video's id."))
                    .put("what", one(listOf("head", "point"), "head follows a face, the largest unless x and y say which. point follows whatever is at x and y."))
                    .put("x", kind("number", "0 is the frame's left, 1 its right.")).put("y", kind("number", "0 is its top, 1 its bottom."))
                    .put("size", kind("number", "point: how large it is, a share of the frame's shorter side, 0.04 to 0.8."))
                    .put("time", kind("number", "The timeline's second at which it is there; the middle of the clip when left out.")),
            ),
        ),
        AiTool(SPEECH, "What is said in the edit, every word and pause numbered, for cut_speech. Listens first when nobody has, which may take minutes on a long video.", null),
        AiTool(SOUNDS, "The sounds that can be laid on the timeline with place_sound: whooshes, impacts, the person's own.", null),
        AiTool(RUN, RUN_WORDS, run {
            fun number(about: String) = kind("number", about)
            val clip = kind("string", "The clip's id, from the timeline.")
            val keys = JSONObject().put("type", "array").put("description", "set_keys and set_effect_keys: the keys.").put(
                "items",
                JSONObject().put("type", "object").put("required", JSONArray(listOf("time", "value"))).put(
                    "properties",
                    JSONObject().put("time", number("The timeline's seconds, inside the clip.")).put("value", number("The value there."))
                        .put("curve", one(listOf("linear", "smooth", "ease_in", "ease_out", "overshoot", "snap"), "How it is reached.")),
                ),
            )
            val place = JSONObject().put("type", "object").put("description", "head_bump: the head by hand, shares of the picture: x and y of its middle, size crown to chin.").put("required", JSONArray(listOf("x", "y", "size"))).put(
                "properties", JSONObject().put("x", number("0 to 1.")).put("y", number("0 to 1.")).put("size", number("0.04 to 1.")),
            )
            val fields = JSONObject()
                .put("do", one(BRIDGE, "The action."))
                .put("clip", clip)
                .put("clips", names("remove_clips, motion_blur, reframe, live_photo, collage: their ids; motion_blur takes every picture when left out, reframe every video, live_photo every photo. collage: 2 to 9, in the order of its cells."))
                .put("start", number("move_clip, trim_clip, add_text, doodle: seconds.")).put("end", number("trim_clip, add_text: seconds."))
                .put("track", kind("string", "move_clip: another lane's id. attach, attach_effect: the track follow named."))
                .put("film", kind("string", "attach: the video it was followed in; clip is what goes along, a title, a sticker or a picture over it."))
                .put("with_size", kind("boolean", "attach: grows as the thing does, true when left out.")).put("with_turn", kind("boolean", "attach: turns as it does, true when left out."))
                .put("snap", kind("boolean", "attach: right on the thing, moved by dx and dy; without it, as far off as it is now.")).put("dx", number("attach with snap: right, in widths of the thing.")).put("dy", number("attach with snap: down, in its heights; -1 is over a head."))
                .put("lost", one(listOf("glide", "hold", "hide"), "attach, attach_effect: while the thing is not seen.")).put("smooth", number("attach, attach_effect: how much shaking is evened out, 0 to 100."))
                .put("shape", one(listOf("circle", "rectangle"), "attach_effect: where it works.")).put("grow", number("attach_effect: that place against the thing, 1.3 when left out.")).put("outside", kind("boolean", "attach_effect: everywhere but there."))
                .put("times", JSONObject().put("type", "array").put("items", JSONObject().put("type", "number")).put("description", "split_clip, remove_keys: seconds."))
                .put("ripple", kind("boolean", "remove_clips: close the hole."))
                .put("speed", number("set_speed: 1 is normal."))
                .put("x", number("set_transform: across from the middle, a share of the frame's width.")).put("y", number("set_transform, add_text: down from the middle, a share of its height."))
                .put("scale", number("set_transform: 1 is as fitted.")).put("scale_x", number("set_transform: width beyond the scale.")).put("scale_y", number("set_transform: height beyond the scale."))
                .put("rotation", number("set_transform: clockwise degrees.")).put("opacity", number("set_transform: 0 to 1."))
                .put("anchor_x", number("set_transform: the point it turns about, 0.5 its right edge.")).put("anchor_y", number("set_transform: the same, down."))
                .put("fill", kind("boolean", "set_transform: cover the frame."))
                .put("width", kind("integer", "reframe: the project's new frame in pixels, with height; left out, the frame stays.")).put("height", kind("integer", "reframe: 1080 by 1920 is 9:16."))
                .put("property", one(listOf("x", "y", "scale", "scale_x", "scale_y", "rotation", "opacity", "volume"), "set_keys, move_key, remove_keys: which number."))
                .put("keys", keys).put("replace", kind("boolean", "set_keys: the old keys go first."))
                .put("from", number("move_key: where the key is.")).put("to", number("move_key: where it goes, in seconds. move_effect: its new place in the chain, counted from 0."))
                .put("effect", kind("string", "add_effect, attach_effect: its id.")).put("index", kind("integer", "The effect's place in the clip's chain, counted from 0."))
                .put("params", JSONObject().put("type", "object").put("description", "Knobs by key, as get_effect_stack names them.").put("additionalProperties", JSONObject().put("type", "number")))
                .put("param", kind("string", "set_effect_keys: the knob.")).put("enabled", kind("boolean", "set_effect."))
                .put("preset", kind("string", "shake: ${SHAKES.joinToString()}. head_bump: ${HEAD_BUMPS.joinToString()}."))
                .put("intensity", number("shake: 100 is its own strength. mixtape, football: 0 to 100."))
                .put("everyone", kind("boolean", "head_bump: every head in the picture.")).put("head", kind("integer", "head_bump: which head, 0 the largest."))
                .put("bass", number("head_bump: how much the song's force tells, 0 to 100.")).put("place", place)
                .put("cutout", kind("boolean", "duplicate_over: the copy is the character alone."))
                .put("side", one(listOf("below", "left", "right", "front", "both", "behind"), "cutout_in: where the character comes in from, below, left, right or front. clones: where the copies are, both, left, right or behind for a trail.")).put("dark", number("cutout_in: how dark the clip before goes, 0 to 100."))
                .put("outline", kind("boolean", "cutout_in: a white line around them. Only when the person asks for an outline.")).put("subject", one(listOf("person", "object", "auto"), "duplicate_over, cutout_in, live_photo, clones: who is cut out; object for a drawn character."))
                .put("cutouts", kind("boolean", "mixtape: characters come in cut out before some of the cuts.")).put("pace", one(listOf("song", "beat", "two_beats"), "mixtape: how often the picture changes after the drop; song when left out, faster and slower with the song.")).put("amount", number("motion_blur: 0 to 200, 60 is usual, 0 takes it off. live_photo: how far, 0 to 100, 50 is usual.")).put("motion_blur", number("The same. mixtape: 55 when left out; football: 150."))
                .put("dark_look", kind("boolean", "mixtape: dark and cold after the drop."))
                .put("second_wave", kind("boolean", "mixtape: after the drop a screen with foe_words, a silhouette, one more picture with a head bump, and a second drop.")).put("foe_words", kind("string", "mixtape: that screen's words, A new foe has appeared! when left out."))
                .put("mirror", kind("boolean", "set_transform. mixtape: the pictures before a drop are mirrored on every beat."))
                .put("transition", kind("string", "add_transition: its id.")).put("seconds", number("add_transition, cutout_in, face_zoom, collage, doodle: how long."))
                .put("text", kind("string", "add_text: the words.")).put("look", one(listOf("meme", "big", "tag"), "add_text: meme under the picture, big in the middle, tag in blackletter."))
                .put("question", kind("string", "mixtape: the words under the first pictures, as WHO'S THE GOAT?")).put("answer", kind("string", "mixtape: a word put together a letter a beat, up to 8 letters."))
                .put("tag", kind("string", "The editor's name. mixtape: in the drop's flash; football: on the black at the end.")).put("length", number("mixtape, football: seconds in all."))
                .put("head_bump", one(HEAD_BUMPS, "mixtape: how the heads move.")).put("no_head_bump", kind("boolean", "mixtape.")).put("no_intro", kind("boolean", "mixtape, football: straight in at the drop."))
                .put("flash_every", kind("integer", "mixtape: a white cut every so many beats, 2 to 16.")).put("shuffle", kind("integer", "mixtape, football, repeat_edit: another number, another choice of moments."))
                .put("pattern", kind("string", "repeat_edit: the video whose cuts are repeated; it goes, its sound stays.")).put("no_sound", kind("boolean", "repeat_edit: its sound goes too."))
                .put("way", one(listOf("in_turn", "in", "out", "left", "right"), "live_photo: which way the camera goes.")).put("blur", number("live_photo: how blurred what is behind is, 0 to 100."))
                .put("count", kind("integer", "clones: 1 to 6.")).put("delay", number("clones: seconds between one and the next, 0 to 2.")).put("spread", number("clones: how far apart, a share of the frame's width, 0.18 is usual."))
                .put("layout", one(listOf("grid", "rows", "columns", "big_top", "big_left"), "collage.")).put("gap", number("collage: 0 to 10.")).put("round", number("collage: round corners, 0 to 100."))
                .put("stagger", number("collage: seconds between one cell coming in and the next.")).put("on_beats", kind("boolean", "collage: the cells come in on the song's beats; listen_to_song first."))
                .put("draw", number("doodle: seconds it takes to draw itself.")).put("wipe", number("doodle: seconds it takes to go at the end."))
                .put(
                    "lines",
                    JSONObject().put("type", "array").put("description", "doodle: the lines in order, as a circle round something or an arrow.").put(
                        "items",
                        JSONObject().put("type", "object").put("required", JSONArray(listOf("points"))).put(
                            "properties",
                            JSONObject()
                                .put("points", JSONObject().put("type", "array").put("description", "Each [x, y], shares of the frame from its top left.").put("items", JSONObject().put("type", "array").put("items", JSONObject().put("type", "number"))))
                                .put("color", kind("string", "#rrggbb.")).put("width", number("A share of the frame's shorter side, 0.015 is usual.")).put("ink", one(listOf("marker", "neon", "sticker"), "marker when left out.")),
                        ),
                    ),
                )
                .put("caption", kind("string", "football: words on a white strip at the top until the drop."))
                .put("zoom", one(listOf("in_turn", "in", "out"), "football: which way the shots zoom; in_turn when left out."))
                .put("light", number("football: light at every cut, 0 to 100, 30 when left out.")).put("no_reverse", kind("boolean", "football: videos play only forward."))
                .put("doubles", kind("boolean", "football: now and then two shots in a beat.")).put("strobe", kind("boolean", "football: every fourth shot flickers grey."))
                .put("no_look", kind("boolean", "football: the colours stay as they are."))
            JSONObject().put("type", "object").put("required", JSONArray(listOf("actions"))).put(
                "properties",
                JSONObject().put("actions", JSONObject().put("type", "array").put("items", JSONObject().put("type", "object").put("required", JSONArray(listOf("do"))).put("properties", fields))),
            )
        }),
    )

    /** An action of [RUN] as the engine takes it: two of the words here mean something else in another action, which one list of fields cannot say. */
    fun engine(action: JSONObject): JSONObject {
        val out = JSONObject(action.toString())
        if (out.optString("do") != "attach") return out
        for ((ours, its) in listOf("film" to "to", "with_size" to "scale", "with_turn" to "rotation")) if (out.has(ours)) out.put(its, out.remove(ours))
        return out
    }

    /** The app's own actions that a service may ask for. */
    val OWN = listOf(
        "beat_edit", "add_effect", "add_preset", "add_transition", "colour", "cutout", "clear_effects", "apply_fix", "speed", "time_remap", "reverse_remap", "reverse", "smooth_slow_motion",
        "stabilize", "cut_speech", "voice", "volume", "duck", "place_sound",
    )
    val FILLERS = listOf("hesitation", "repeat", "phrase")

    val INPUT: JSONObject =
            JSONObject().put("type", "object").put("required", JSONArray(listOf("say", "actions"))).put(
                "properties",
                JSONObject()
                    .put("say", kind("string", "One or two short sentences for the person, in their language."))
                    .put(
                        "actions",
                        JSONObject().put("type", "array").put(
                            "items",
                            JSONObject().put("type", "object").put("required", JSONArray(listOf("do"))).put(
                                "properties",
                                JSONObject()
                                    .put("do", one(OWN, "The action."))
                                    .put("scope", one(listOf("selected", "all"), "Which clips, for add_effect, add_preset, add_transition, colour, cutout, clear_effects, speed, time_remap, stabilize, voice and volume. all when left out."))
                                    .put("clip", kind("string", "One clip instead of a scope: its id from the timeline."))
                                    .put("number", kind("integer", "apply_fix: the number of what check_project found, one with canFix."))
                                    .put("style", kind("string", "beat_edit: a style's name to start from."))
                                    .put("pace", one(listOf("auto", "bar", "second", "beat", "half"), "beat_edit: how often the picture changes; half is twice a beat."))
                                    .put("velocity", kind("number", "beat_edit: how strong the speed ramps are, 0 to 100."))
                                    .put("strength", kind("number", "beat_edit: how strong the hits are, 0 to 150; 100 is the style's own."))
                                    .put("density", kind("number", "beat_edit: how many of the ordinary beats get a hit, 0 to 100."))
                                    .put("length", kind("number", "beat_edit: seconds the whole edit is to be; 0 for the whole song."))
                                    .put("hits", names("beat_edit: hits for the ordinary beats."))
                                    .put("strong_hits", names("beat_edit: hits for the strong beats."))
                                    .put("transitions", names("beat_edit: transitions for some strong beats."))
                                    .put("look", names("beat_edit: effects on the whole edit."))
                                    .put("calm_before_drop", kind("boolean", "beat_edit: fewer cuts and light hits before the drop."))
                                    .put("start_near_drop", kind("boolean", "beat_edit, with a length: start the song so the drop is in the edit."))
                                    .put("shuffle", kind("boolean", "beat_edit: pick other moments than last time."))
                                    .put("id", kind("string", "add_effect, add_preset, add_transition and place_sound: the exact id."))
                                    .put("layer", kind("boolean", "add_preset: on a layer over everything instead of on the clips."))
                                    .put("exposure", kind("number", "colour: -3 to 3."))
                                    .put("contrast", kind("number", "colour: -100 to 100, as are saturation, highlights, shadows and warmth."))
                                    .put("saturation", kind("number", "colour."))
                                    .put("highlights", kind("number", "colour."))
                                    .put("shadows", kind("number", "colour."))
                                    .put("warmth", kind("number", "colour: plus is warmer."))
                                    .put("sharpen", kind("number", "colour: 0 to 100, as are fade and vignette."))
                                    .put("fade", kind("number", "colour."))
                                    .put("vignette", kind("number", "colour."))
                                    .put("subject", one(listOf("person", "object"), "cutout: what is cut out."))
                                    .put("cutout_look", kind("string", "cutout: what the character wears."))
                                    .put("behind", one(BEHIND, "cutout: what is done to the background."))
                                    .put("amount", kind("number", "add_effect: how much, usually 0 to 100."))
                                    .put("seconds", kind("number", "add_transition: how long."))
                                    .put("value", kind("number", "speed: 1 is normal, 0.5 half. volume: 0 to 200, 100 is as recorded."))
                                    .put("smoothness", kind("number", "stabilize: how much of the camera's shake goes, 0 to 100, 50 when left out."))
                                    .put("tripod", kind("boolean", "stabilize: the picture held completely still."))
                                    .put("off", kind("boolean", "stabilize, voice: back to how it was recorded."))
                                    .put("pauses", kind("boolean", "cut_speech: every pause goes."))
                                    .put("fillers", JSONObject().put("type", "array").put("items", one(FILLERS, "hesitation is um and er, repeat a word said twice, phrase like you know.")).put("description", "cut_speech: all of these go."))
                                    .put(
                                        "cuts",
                                        JSONObject().put("type", "array").put("description", "cut_speech: pieces of the text to cut, each as [first, last] by the numbers read_speech gave.")
                                            .put("items", JSONObject().put("type", "array").put("items", JSONObject().put("type", "integer"))),
                                    )
                                    .put("sound", one(listOf("speech", "vocals"), "voice: speech takes noise off somebody talking, vocals parts the singing of a song from its music."))
                                    .put("voice_level", kind("number", "voice: 0 to 200, 100 when left out; 0 takes the voice away."))
                                    .put("rest_level", kind("number", "voice: the noise or the music, 0 to 200, 0 when left out."))
                                    .put("level", kind("number", "duck: how loud the music stays while somebody speaks, 0 to 100, 25 when left out."))
                                    .put("time", kind("number", "place_sound: the timeline's second it starts at."))
                                    .put("graph", kind("integer", "time_remap: one of the speed graphs, 1 to 5."))
                                    .put(
                                        "points",
                                        JSONObject().put("type", "array").put("description", "time_remap: a graph of its own instead, 2 to 9 points in order.").put(
                                            "items",
                                            JSONObject().put("type", "object").put("required", JSONArray(listOf("at", "speed"))).put(
                                                "properties",
                                                JSONObject().put("at", kind("number", "Share of the clip, 0 to 1.")).put("speed", kind("number", "Speed there, 0.1 to 10.")),
                                            ),
                                        ),
                                    ),
                            ),
                        ),
                    ),
            )

    /** The tool that ends a turn. */
    val EDIT = AiTool("edit", "Carries out actions in the editor, in order.", INPUT)

    // -- for a small model --

    private fun tool(name: String, about: String, needs: List<String>, vararg fields: Pair<String, JSONObject>) = AiTool(
        name, about,
        JSONObject().put("type", "object").put("required", JSONArray(needs)).put("properties", JSONObject().apply { for ((key, field) in fields) put(key, field) }),
    )

    private val which = "scope" to one(listOf("selected", "all"), "selected: only the chosen clip. all: every clip.")

    /** What it may look at. */
    val SMALL_LOOKS = listOf(AiTool(CHECK, "Finds what is wrong with the edit. Use it when asked what is wrong, what to improve or to fix something.", null))

    /** Says something and does nothing. */
    private const val ANSWER = "answer"

    /**
     * The actions one tool each, with nothing inside anything: asked for a
     * list of actions in one call, the model on the phone left it empty or
     * put it together wrong (4 of 10 plain requests right, `Local AI`).
     */
    fun small(styles: List<String>, transitions: List<String>) = listOf(
        tool("make_edit", "Makes a whole edit of the clips to the beat of the song.", listOf("style"), "style" to one(styles, "The style."), "length" to kind("number", "Seconds, when the person says how long.")),
        tool("add_preset", "Puts a shake, glitch, glow, impact or other look on clips.", listOf("id", "scope"), "id" to kind("string", "The id of the preset, from the list."), which),
        tool("add_transition", "Puts transitions between clips.", listOf("id"), "id" to one(transitions, "The transition.")),
        tool(
            "set_colour", "Changes colour and light. Give only what changes, from -100 to 100.", listOf("scope"),
            "warmth" to kind("number", "Plus is warmer, minus colder."), "contrast" to kind("number", "Plus is more."), "brightness" to kind("number", "Plus is brighter."),
            "saturation" to kind("number", "Plus is richer. -100 is black and white."), which,
        ),
        tool("set_speed", "Changes how fast clips play.", listOf("value", "scope"), "value" to kind("number", "1 is normal, 0.5 is half as fast, 2 is twice as fast."), which),
        tool("speed_ramp", "Makes the speed change inside clips: velocity.", listOf("scope"), which),
        tool("reverse", "Plays the chosen clip backwards.", emptyList()),
        tool("smooth_slow_motion", "Makes slow motion of the chosen clip smooth.", emptyList()),
        tool("cut_out", "Cuts the person out of the background.", listOf("behind"), "behind" to one(BEHIND, "What is done to the background.")),
        tool("head_bump", "Makes a head nod to the beat while the body stays still.", listOf("preset", "scope"), "preset" to one(HEAD_BUMPS, "The kind. side_to_side when not said."), which),
        tool("mixtape_edit", "Makes a whole edit in the mixtape style: a question with nodding heads, a drop, a new shot on every beat.", emptyList(), "question" to kind("string", "The question's words, if the person gave them."), "length" to kind("number", "Seconds, when the person says how long.")),
        tool("football_edit", "Makes a whole edit in the football style: the goal, a drop, then shots that zoom and play there and back on every beat.", emptyList(), "caption" to kind("string", "The words at the top, if the person gave them."), "length" to kind("number", "Seconds, when the person says how long.")),
        tool("stabilize", "Takes the shake of the camera out of videos: makes them steady.", listOf("scope"), which),
        tool("cut_pauses", "Cuts the silent pauses out of speech.", emptyList()),
        tool("clean_sound", "Takes noise off speech, or parts the singing of a song from its music.", listOf("keep"), "keep" to one(listOf("speech", "vocals", "music"), "What is left: speech without noise, vocals without music, music without vocals.")),
        tool("duck_music", "Makes the music quieter while somebody speaks.", emptyList()),
        tool("clear_effects", "Takes all effects off.", listOf("scope"), which),
        tool("apply_fix", "Puts right one thing that check_project found.", listOf("number"), "number" to kind("integer", "Its number.")),
        tool(ANSWER, "Tells the person something and changes nothing. Use it after check_project when asked what is wrong or what to improve.", listOf("text"), "text" to kind("string", "One to three short sentences in the person's language.")),
    )

    /**
     * What a model called a tool with, as JSON. Its numbers come in a type
     * of the runtime's own, which `JSONObject(map)` turns into nothing.
     */
    fun input(given: Map<String, Any?>): JSONObject = JSONObject().apply { for ((key, value) in given) put(key, plain(value)) }

    private fun plain(value: Any?): Any = when (value) {
        null -> JSONObject.NULL
        is Boolean, is String -> value
        is Number -> value.toDouble().let { if (it % 1.0 == 0.0 && kotlin.math.abs(it) < 1e9) it.toInt() else it }
        is Map<*, *> -> JSONObject().apply { for ((key, one) in value) put(key.toString(), plain(one)) }
        is Iterable<*> -> JSONArray().apply { for (one in value) put(plain(one)) }
        else -> value.toString()
    }

    /** Its calls as the [EDIT] tool's input, which is what the app carries out. */
    fun gathered(calls: List<Pair<String, JSONObject>>, words: String): JSONObject {
        var say = words
        val actions = JSONArray()
        for ((name, input) in calls) {
            val action = JSONObject()
            fun take(vararg keys: String) = keys.forEach { key -> if (input.has(key) && !input.isNull(key)) action.put(key, input.get(key)) }
            take("scope")
            when (name) {
                ANSWER -> {
                    say = input.optString("text").ifBlank { say }
                    continue
                }
                "make_edit" -> action.put("do", "beat_edit").also { take("style", "length") }
                "head_bump" -> action.put("do", name).also { take("preset") }
                "mixtape_edit" -> action.put("do", "mixtape").also { take("question", "length") }
                "football_edit" -> action.put("do", "football").also { take("caption", "length") }
                "set_colour" -> {
                    take("warmth", "contrast", "saturation")
                    if (input.has("brightness")) action.put("exposure", input.optDouble("brightness", 0.0) / 50)
                    action.put("do", "colour")
                }
                "set_speed" -> action.put("do", "speed").also { take("value") }
                "speed_ramp" -> action.put("do", "time_remap").put("graph", 3)
                "cut_out" -> action.put("do", "cutout").put("subject", "person").also { take("behind") }
                "cut_pauses" -> action.put("do", "cut_speech").put("pauses", true)
                "duck_music" -> action.put("do", "duck")
                "clean_sound" -> {
                    val keep = input.optString("keep")
                    action.put("do", "voice").put("scope", "all").put("sound", if (keep == "speech") "speech" else "vocals")
                    if (keep == "music") action.put("voice_level", 0).put("rest_level", 100)
                }
                else -> action.put("do", name).also { take("id", "number") }
            }
            actions.put(action)
        }
        return JSONObject().put("say", say.replace("**", "")).put("actions", actions)
    }

    /** What it is told: little, since it reads slowly and has little room. */
    fun shortWords(presets: List<String>): String = buildString {
        append("You control OverFlow, a video editor on a phone. Do what the person asks by calling the tools; several calls when several things are asked. ")
        append("Do only what was asked. Do not ask questions.\n")
        append("If the person says selected, chosen or this clip, scope is selected. Otherwise scope is all.\n")
        append("Asked to fix something: call check_project, then apply_fix with the number of the one that matches. ")
        append("Asked what is wrong or what to improve: call check_project, then answer.\n")
        append("Presets for add_preset: ").append(presets.joinToString()).append(".")
    }
}
