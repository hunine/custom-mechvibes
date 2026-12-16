//! Custom Mechvibes: play mechanical keyboard sounds on key press (and release, if the pack has it).
//! Usage: custom-mechvibes [PACK] [VOLUME 0.0-1.0] [MOUSE_PACK] [--surround [--trackpad]]
//! PACK is a folder name inside ./packs or a path to a Mechvibes sound pack (config.json, v1 or v2).
//! Without it, the first keyboard pack in ./packs is used; if there is none, a synthetic click.
//! MOUSE_PACK is a v2 pack with "soundpack_type": "Mouse"; without it, the first one in ./packs.
//! With no mouse pack, mouse buttons borrow a key's sound and the wheel is silent.
//! Default: plain stereo playback. With --surround, sounds are panned left/right by key position (constant-power
//! pan; use headphones, PAN_WIDTH sets how far). Mouse sounds then sit to the right; with --trackpad, in front.
//! Any v2 definition may add "volume": 0.0-2.0 to scale that one sound (our extension, default 1.0).

use rdev::{Button, EventType, Key, listen};
use rodio::buffer::SamplesBuffer;
use rodio::source::ChannelVolume;
use rodio::{Decoder, OutputStream, Source};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use std::{env, fs, fs::File, io::BufReader, path::{Path, PathBuf}};

type Clip = SamplesBuffer<i16>;
type Sound = (Clip, Option<Clip>); // (key-down, key-up)

struct Pack {
    clips: HashMap<&'static str, Sound>, // keyed by KeyboardEvent.code name ("KeyA", "Space"...)
    fallback: Vec<Sound>,                // used for keys the pack does not define
}

/// (rdev key, Mechvibes v1 keycode = libuiohook scancode, Mechvibes v2 name = KeyboardEvent.code)
const KEYS: &[(Key, u32, &str)] = {
    use Key::*;
    &[
        (Escape, 1, "Escape"), (Num1, 2, "Digit1"), (Num2, 3, "Digit2"), (Num3, 4, "Digit3"),
        (Num4, 5, "Digit4"), (Num5, 6, "Digit5"), (Num6, 7, "Digit6"), (Num7, 8, "Digit7"),
        (Num8, 9, "Digit8"), (Num9, 10, "Digit9"), (Num0, 11, "Digit0"), (Minus, 12, "Minus"),
        (Equal, 13, "Equal"), (Backspace, 14, "Backspace"), (Tab, 15, "Tab"), (KeyQ, 16, "KeyQ"),
        (KeyW, 17, "KeyW"), (KeyE, 18, "KeyE"), (KeyR, 19, "KeyR"), (KeyT, 20, "KeyT"),
        (KeyY, 21, "KeyY"), (KeyU, 22, "KeyU"), (KeyI, 23, "KeyI"), (KeyO, 24, "KeyO"),
        (KeyP, 25, "KeyP"), (LeftBracket, 26, "BracketLeft"), (RightBracket, 27, "BracketRight"),
        (Return, 28, "Enter"), (ControlLeft, 29, "ControlLeft"), (KeyA, 30, "KeyA"), (KeyS, 31, "KeyS"),
        (KeyD, 32, "KeyD"), (KeyF, 33, "KeyF"), (KeyG, 34, "KeyG"), (KeyH, 35, "KeyH"),
        (KeyJ, 36, "KeyJ"), (KeyK, 37, "KeyK"), (KeyL, 38, "KeyL"), (SemiColon, 39, "Semicolon"),
        (Quote, 40, "Quote"), (BackQuote, 41, "Backquote"), (ShiftLeft, 42, "ShiftLeft"),
        (BackSlash, 43, "Backslash"), (KeyZ, 44, "KeyZ"), (KeyX, 45, "KeyX"), (KeyC, 46, "KeyC"),
        (KeyV, 47, "KeyV"), (KeyB, 48, "KeyB"), (KeyN, 49, "KeyN"), (KeyM, 50, "KeyM"),
        (Comma, 51, "Comma"), (Dot, 52, "Period"), (Slash, 53, "Slash"), (ShiftRight, 54, "ShiftRight"),
        (KpMultiply, 55, "NumpadMultiply"), (Alt, 56, "AltLeft"), (Space, 57, "Space"),
        (CapsLock, 58, "CapsLock"), (F1, 59, "F1"), (F2, 60, "F2"), (F3, 61, "F3"), (F4, 62, "F4"),
        (F5, 63, "F5"), (F6, 64, "F6"), (F7, 65, "F7"), (F8, 66, "F8"), (F9, 67, "F9"), (F10, 68, "F10"),
        (KpMinus, 74, "NumpadSubtract"), (KpPlus, 78, "NumpadAdd"), (F11, 87, "F11"), (F12, 88, "F12"),
        (KpReturn, 3612, "NumpadEnter"), (ControlRight, 3613, "ControlRight"),
        (KpDivide, 3637, "NumpadDivide"), (PrintScreen, 3639, "PrintScreen"), (AltGr, 3640, "AltRight"),
        (Home, 3655, "Home"), (PageUp, 3657, "PageUp"), (End, 3663, "End"), (PageDown, 3665, "PageDown"),
        (Insert, 3666, "Insert"), (Delete, 3667, "Delete"), (MetaLeft, 3675, "MetaLeft"),
        (MetaRight, 3676, "MetaRight"), (UpArrow, 57416, "ArrowUp"), (LeftArrow, 57419, "ArrowLeft"),
        (RightArrow, 57421, "ArrowRight"), (DownArrow, 57424, "ArrowDown"),
        (Kp0, 82, "Numpad0"), (Kp1, 79, "Numpad1"), (Kp2, 80, "Numpad2"), (Kp3, 81, "Numpad3"),
        (Kp4, 75, "Numpad4"), (Kp5, 76, "Numpad5"), (Kp6, 77, "Numpad6"), (Kp7, 71, "Numpad7"),
        (Kp8, 72, "Numpad8"), (Kp9, 73, "Numpad9"), (KpDelete, 83, "NumpadDecimal"),
    ]
};

/// Mechvibes v2 mouse definition names.
const MOUSE: &[&str] = &["MouseLeft", "MouseRight", "MouseMiddle", "MouseWheelUp", "MouseWheelDown"];

fn mouse_name(b: Button) -> Option<&'static str> {
    match b {
        Button::Left => Some("MouseLeft"),
        Button::Right => Some("MouseRight"),
        Button::Middle => Some("MouseMiddle"),
        Button::Unknown(_) => None,
    }
}

/// Key whose sound a mouse button borrows when there is no mouse pack (left/right on home row so they differ, others on Space).
fn mouse_key(b: Button) -> Key {
    match b {
        Button::Left => Key::KeyF,
        Button::Right => Key::KeyJ,
        _ => Key::Space,
    }
}

/// How far the keyboard spreads across the stereo field: 0.0 = mono, 1.0 = edge keys fully in one ear.
/// shortcut: rodio's own SpatialSink caps the left/right difference at 6 dB, too subtle to hear, so we pan ourselves.
const PAN_WIDTH: f32 = 0.9;

/// Constant-power (left, right) gains for a key; x in -1.0 ..= 1.0 is clamped.
/// Keyboard is farther from the listener than the pointer (screen, keyboard, trackpad, person), so a bit quieter.
const KEY_GAIN: f32 = 0.8;
/// shortcut: rdev can't tell a trackpad from a mouse, so the user picks with --trackpad.
const MOUSE_X: f32 = 0.5; // external mouse: right of the keyboard
const TRACKPAD_X: f32 = 0.0; // trackpad: centred in front

fn pan_gains(x: f32) -> [f32; 2] {
    let a = (x * PAN_WIDTH).clamp(-1.0, 1.0);
    let t = (a + 1.0) * std::f32::consts::FRAC_PI_4;
    [t.cos(), t.sin()]
}

const ROWS: [(&str, f32); 4] = [
    ("Backquote Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace", 0.0),
    ("Tab KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Backslash", 0.5),
    ("CapsLock KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Enter", 0.75),
    ("ShiftLeft KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight", 1.25),
];

/// Horizontal position -1.0 (far left) ..= 1.0 (right edge of the main block); nav/numpad/mouse go beyond.
fn key_x(name: &str) -> f32 {
    for (row, stagger) in ROWS {
        if let Some(i) = row.split_whitespace().position(|n| n == name) {
            return (i as f32 + stagger) / 14.0 * 2.0 - 1.0;
        }
    }
    match name {
        "Space" => 0.0,
        n if n.starts_with("Arrow") || n.starts_with("Numpad") => 1.3,
        "Home" | "End" | "PageUp" | "PageDown" | "Insert" | "Delete" | "PrintScreen" => 1.15,
        n if n.ends_with("Left") => -0.8,
        n if n.ends_with("Right") => 0.8,
        n => n.strip_prefix('F').and_then(|d| d.parse::<f32>().ok()).map_or(0.0, |f| (f - 6.5) / 6.5),
    }
}

fn key_code(k: Key) -> &'static str {
    KEYS.iter().find(|(key, _, _)| *key == k).map_or("", |(_, _, n)| *n)
}

fn decode(path: &Path) -> (Vec<i16>, u16, u32) {
    let file = File::open(path).unwrap_or_else(|e| panic!("open {}: {e}", path.display()));
    let dec = Decoder::new(BufReader::new(file)).unwrap_or_else(|e| panic!("decode {}: {e}", path.display()));
    let (ch, rate) = (dec.channels(), dec.sample_rate());
    (dec.collect(), ch, rate)
}

/// Cut [start_ms, end_ms) out of interleaved samples.
fn slice(samples: &[i16], ch: u16, rate: u32, start_ms: f64, end_ms: f64) -> Vec<i16> {
    let frame = |ms: f64| ((ms * rate as f64 / 1000.0) as usize * ch as usize).min(samples.len());
    samples[frame(start_ms)..frame(end_ms).max(frame(start_ms))].to_vec()
}

/// v2 key name, or v1 numeric keycode converted to its v2 name.
fn key_name(k: &str) -> Option<&'static str> {
    let code: Option<u32> = k.parse().ok();
    KEYS.iter().find(|(_, c, n)| *n == k || Some(*c) == code).map(|(_, _, n)| *n)
        .or_else(|| MOUSE.iter().find(|n| **n == k).copied())
}

type Range = (f64, f64);

/// Returns (key-down, key-up) as (start_ms, end_ms). v1: [start, duration], no key-up;
/// v2: {"timing": [[start, end], [start, end]?]}.
fn range(def: &Value, v2: bool) -> Option<(Range, Option<Range>)> {
    let pair = |p: &Value| Some((p[0].as_f64()?, p[1].as_f64()?));
    if v2 {
        Some((pair(&def["timing"][0])?, pair(&def["timing"][1])))
    } else {
        let (a, b) = pair(def)?;
        Some(((a, a + b), None))
    }
}

/// Sound file for a multi-type define. v1: "file.wav"; v2: {"audio_file": "file.wav"} (best guess at v2 multi).
fn multi_file(def: &Value) -> Option<&str> {
    def.as_str().or_else(|| def["audio_file"].as_str())
}

/// Scale samples by the definition's optional "volume" (our extension, not standard Mechvibes; default 1.0).
fn apply_volume(samples: Vec<i16>, def: &Value) -> Vec<i16> {
    match def["volume"].as_f64() {
        Some(v) if v != 1.0 => samples.into_iter().map(|x| (x as f64 * v).clamp(i16::MIN as f64, i16::MAX as f64) as i16).collect(),
        _ => samples,
    }
}

fn read_config(dir: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.join("config.json")).expect("read config.json"))
        .expect("parse config.json")
}

/// `arg` as a path or a name inside `packs`; without it, the first pack there of the wanted kind.
fn pick(arg: Option<&String>, packs: &Path, mouse: bool) -> Option<PathBuf> {
    match arg {
        Some(a) if Path::new(a).is_dir() => Some(PathBuf::from(a)),
        Some(a) => Some(packs.join(a)),
        None => {
            let mut dirs: Vec<_> = fs::read_dir(packs).ok()?.flatten().map(|e| e.path())
                .filter(|p| p.join("config.json").is_file())
                .filter(|p| (read_config(p)["soundpack_type"] == "Mouse") == mouse)
                .collect();
            dirs.sort();
            dirs.into_iter().next()
        }
    }
}

fn load_pack(dir: &Path) -> Pack {
    let cfg = read_config(dir);
    let v2 = cfg.get("definitions").is_some();
    let defines = cfg[if v2 { "definitions" } else { "defines" }].as_object().expect("config.json: no key definitions");
    let method = if v2 { &cfg["definition_method"] } else { &cfg["key_define_type"] };
    let mut clips = HashMap::new();

    if method == "multi" {
        for (k, def) in defines {
            if let (Some(name), Some(file)) = (key_name(k), multi_file(def)) {
                let (s, ch, rate) = decode(&dir.join(file));
                // shortcut: no key-up for multi packs, format of their release file unknown.
                clips.insert(name, (SamplesBuffer::new(ch, rate, apply_volume(s, def)), None));
            }
        }
    } else {
        let file = cfg[if v2 { "audio_file" } else { "sound" }].as_str().expect("config.json: no audio file");
        let (s, ch, rate) = decode(&dir.join(file));
        for (k, def) in defines {
            if let (Some(name), Some((down, up))) = (key_name(k), range(def, v2)) {
                let clip = |(a, b): Range| SamplesBuffer::new(ch, rate, apply_volume(slice(&s, ch, rate, a, b), def));
                clips.insert(name, (clip(down), up.map(clip)));
            }
        }
    }
    assert!(!clips.is_empty(), "sound pack defines no sounds");
    let ups = clips.values().filter(|c| c.1.is_some()).count();
    println!("Loaded pack '{}' ({} keys, {ups} with release sound)", cfg["name"].as_str().unwrap_or("?"), clips.len());
    let fallback = clips.values().cloned().collect();
    Pack { clips, fallback }
}

/// Decaying noise burst; pitch varies slightly with `seed` so keys don't all sound identical.
fn synth_click(seed: u32) -> Clip {
    let rate = 44_100;
    let mut x = seed.wrapping_mul(2_654_435_761) | 1;
    let samples: Vec<i16> = (0..rate * 35 / 1000)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let noise = (x as i32 >> 16) as f32 / 32768.0;
            let env = (-(i as f32) / (rate as f32 * 0.004)).exp();
            (noise * env * 20_000.0) as i16
        })
        .collect();
    SamplesBuffer::new(1, rate, samples)
}

fn main() {
    let flag = |f: &str| env::args().any(|a| a == f);
    let (surround, trackpad) = (flag("--surround"), flag("--trackpad"));
    let args: Vec<String> = env::args().filter(|a| !a.starts_with("--")).collect();
    let volume: f32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1.5);
    // shortcut: packs dir is baked in at compile time, fine since this only runs on this machine.
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("packs");
    let mouse: Option<&'static Pack> = pick(args.get(3), &packs, true).map(|d| &*Box::leak(Box::new(load_pack(&d))));
    let pack = match pick(args.get(1), &packs, false) {
        Some(dir) => load_pack(&dir),
        None => {
            println!("No pack in {}, using synthetic click.", packs.display());
            Pack { clips: HashMap::new(), fallback: (0..8).map(|i| (synth_click(i), None)).collect() }
        }
    };
    let pack: &'static Pack = Box::leak(Box::new(pack)); // lives for the whole program; lets closures share it

    let (_stream, handle) = OutputStream::try_default().expect("no audio output device");
    let mut held = HashSet::new(); // ignore OS auto-repeat while a key is held
    println!("Listening... (Ctrl+C to quit). macOS: grant Accessibility/Input Monitoring to your terminal.");

    // rdev::listen must run on the main thread on macOS.
    let sound = move |k: Key| {
        let idx = KEYS.iter().position(|(key, _, _)| *key == k);
        idx.and_then(|i| pack.clips.get(KEYS[i].2))
            .unwrap_or(&pack.fallback[idx.unwrap_or(0) % pack.fallback.len()])
            .clone()
    };
    let mouse_sound = move |name: &str, borrow: Option<Key>| match mouse {
        Some(m) => m.clips.get(name).cloned(),
        None => borrow.map(sound),
    };
    let mut last_wheel = Instant::now() - Duration::from_secs(1);
    let play = move |c: Clip, name: &str| {
        if !surround {
            let _ = handle.play_raw(c.amplify(volume).convert_samples());
            return;
        }
        // shortcut: no halving of summed channels (was volume * 0.5), so very loud packs may clip; lower VOLUME if so.
        let c = c.amplify(volume);
        let (x, gain) = if name.starts_with("Mouse") {
            (if trackpad { TRACKPAD_X } else { MOUSE_X }, 1.0)
        } else {
            (key_x(name), KEY_GAIN)
        };
        let g = pan_gains(x).map(|v| v * gain);
        let _ = handle.play_raw(ChannelVolume::new(c, g.to_vec()).convert_samples());
    };
    listen(move |ev| match ev.event_type {
        EventType::KeyPress(k) if held.insert(k) => play(sound(k).0, key_code(k)),
        EventType::KeyRelease(k) if held.remove(&k) => {
            if let Some(up) = sound(k).1 {
                play(up, key_code(k));
            }
        }
        // mouse buttons don't auto-repeat, so no `held` check needed
        EventType::ButtonPress(b) => {
            if let Some(s) = mouse_sound(mouse_name(b).unwrap_or(""), Some(mouse_key(b))) {
                play(s.0, mouse_name(b).unwrap_or(""));
            }
        }
        EventType::ButtonRelease(b) => {
            if let Some(up) = mouse_sound(mouse_name(b).unwrap_or(""), Some(mouse_key(b))).and_then(|s| s.1) {
                play(up, mouse_name(b).unwrap_or(""));
            }
        }
        // throttled: trackpads and free-spin wheels send a flood of tiny scroll events
        EventType::Wheel { delta_y, .. } if delta_y != 0 && last_wheel.elapsed() >= Duration::from_millis(40) => {
            last_wheel = Instant::now();
            let wheel = if delta_y > 0 { "MouseWheelUp" } else { "MouseWheelDown" };
            if let Some(s) = mouse_sound(wheel, None) {
                play(s.0, wheel);
            }
        }
        _ => {}
    })
    .expect("cannot listen to keyboard/mouse (missing Accessibility permission?)");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn volume_scales_and_clamps() {
        assert_eq!(apply_volume(vec![100, -100], &json!({"volume": 0.5})), vec![50, -50]);
        assert_eq!(apply_volume(vec![30000], &json!({"volume": 2.0})), vec![i16::MAX]);
        assert_eq!(apply_volume(vec![7], &json!([0, 10])), vec![7]); // v1 define: no volume
    }

    #[test]
    fn keys_pan_left_to_right() {
        let [l, r] = pan_gains(-1.0);
        assert!(l > 0.99 && r < 0.1); // far-left key sits almost entirely in the left ear
        let c = pan_gains(0.0);
        assert!((c[0] - c[1]).abs() < 1e-6);
        assert!(key_x("KeyA") < key_x("KeyG") && key_x("KeyG") < key_x("KeyL"));
        assert_eq!(key_x("Space"), 0.0);
        assert!(key_x("ControlLeft") < 0.0 && key_x("ArrowRight") > key_x("Slash"));
        assert!(KEYS.iter().all(|(_, _, n)| key_x(n).abs() <= 1.7));
    }

    #[test]
    fn slice_is_frame_aligned_and_clamped() {
        let s: Vec<i16> = (0..2000).collect(); // stereo, 1000 frames @ 1000 Hz = 1s
        assert_eq!(slice(&s, 2, 1000, 10.0, 15.0), (20..30).collect::<Vec<_>>());
        assert_eq!(slice(&s, 2, 1000, 990.0, 1040.0).len(), 20); // clamped at end
    }

    #[test]
    fn v1_and_v2_formats() {
        assert_eq!(range(&json!([100, 50]), false), Some(((100.0, 150.0), None)));
        assert_eq!(range(&json!({"timing": [[100, 150]]}), true), Some(((100.0, 150.0), None)));
        assert_eq!(
            range(&json!({"timing": [[100, 150], [150, 200]]}), true),
            Some(((100.0, 150.0), Some((150.0, 200.0))))
        );
        assert_eq!(key_name("30"), Some("KeyA"));
        assert_eq!(key_name("KeyA"), Some("KeyA"));
        assert_eq!(key_name("Nope"), None);
        assert_eq!(key_name("MouseLeft"), Some("MouseLeft"));
    }
}
