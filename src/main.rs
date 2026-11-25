//! Custom Mechvibes: play mechanical keyboard sounds on every key press.
//! Usage: custom-mechvibes [PACK] [VOLUME 0.0-1.0]
//! PACK is a folder name inside ./packs or a path to a Mechvibes sound pack (config.json, v1 or v2).
//! Without it, the first pack in ./packs is used; if there is none, a synthetic click.

use rdev::{EventType, Key, listen};
use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, OutputStream, Source};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::{env, fs, fs::File, io::BufReader, path::Path};

type Clip = SamplesBuffer<i16>;

struct Pack {
    clips: HashMap<&'static str, Clip>, // keyed by KeyboardEvent.code name ("KeyA", "Space"...)
    fallback: Vec<Clip>,                // used for keys the pack does not define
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
}

/// Returns (start_ms, end_ms). v1: [start, duration]; v2: {"timing": [[start, end], ...]} (only key-down used).
fn range(def: &Value, v2: bool) -> Option<(f64, f64)> {
    let pair = if v2 { &def["timing"][0] } else { def };
    let (a, b) = (pair[0].as_f64()?, pair[1].as_f64()?);
    Some(if v2 { (a, b) } else { (a, a + b) })
}

/// Sound file for a multi-type define. v1: "file.wav"; v2: {"audio_file": "file.wav"} (best guess at v2 multi).
fn multi_file(def: &Value) -> Option<&str> {
    def.as_str().or_else(|| def["audio_file"].as_str())
}

fn load_pack(dir: &Path) -> Pack {
    let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("config.json")).expect("read config.json"))
        .expect("parse config.json");
    let v2 = cfg.get("definitions").is_some();
    let defines = cfg[if v2 { "definitions" } else { "defines" }].as_object().expect("config.json: no key definitions");
    let method = if v2 { &cfg["definition_method"] } else { &cfg["key_define_type"] };
    let mut clips = HashMap::new();

    if method == "multi" {
        for (k, def) in defines {
            if let (Some(name), Some(file)) = (key_name(k), multi_file(def)) {
                let (s, ch, rate) = decode(&dir.join(file));
                clips.insert(name, SamplesBuffer::new(ch, rate, s));
            }
        }
    } else {
        let file = cfg[if v2 { "audio_file" } else { "sound" }].as_str().expect("config.json: no audio file");
        let (s, ch, rate) = decode(&dir.join(file));
        for (k, def) in defines {
            if let (Some(name), Some((a, b))) = (key_name(k), range(def, v2)) {
                clips.insert(name, SamplesBuffer::new(ch, rate, slice(&s, ch, rate, a, b)));
            }
        }
    }
    assert!(!clips.is_empty(), "sound pack defines no sounds");
    println!("Loaded pack '{}' ({} keys)", cfg["name"].as_str().unwrap_or("?"), clips.len());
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
    let args: Vec<String> = env::args().collect();
    let volume: f32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(0.8);
    // shortcut: packs dir is baked in at compile time, fine since this only runs on this machine.
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("packs");
    let dir = match args.get(1) {
        Some(a) if Path::new(a).is_dir() => Some(Path::new(a).to_path_buf()),
        Some(a) => Some(packs.join(a)), // pack name inside ./packs
        None => fs::read_dir(&packs).ok().and_then(|rd| {
            let mut dirs: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.join("config.json").is_file()).collect();
            dirs.sort();
            dirs.into_iter().next()
        }),
    };
    let pack = match dir {
        Some(dir) => load_pack(&dir),
        None => {
            println!("No pack in {}, using synthetic click.", packs.display());
            Pack { clips: HashMap::new(), fallback: (0..8).map(synth_click).collect() }
        }
    };

    let (_stream, handle) = OutputStream::try_default().expect("no audio output device");
    let mut held = HashSet::new(); // ignore OS auto-repeat while a key is held
    println!("Listening... (Ctrl+C to quit). macOS: grant Accessibility/Input Monitoring to your terminal.");

    // rdev::listen must run on the main thread on macOS.
    listen(move |ev| match ev.event_type {
        EventType::KeyPress(k) if held.insert(k) => {
            let idx = KEYS.iter().position(|(key, _, _)| *key == k);
            let clip = idx
                .and_then(|i| pack.clips.get(KEYS[i].2))
                .unwrap_or(&pack.fallback[idx.unwrap_or(0) % pack.fallback.len()]);
            let _ = handle.play_raw(clip.clone().amplify(volume).convert_samples());
        }
        EventType::KeyRelease(k) => {
            held.remove(&k);
        }
        _ => {}
    })
    .expect("cannot listen to keyboard (missing Accessibility permission?)");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn slice_is_frame_aligned_and_clamped() {
        let s: Vec<i16> = (0..2000).collect(); // stereo, 1000 frames @ 1000 Hz = 1s
        assert_eq!(slice(&s, 2, 1000, 10.0, 15.0), (20..30).collect::<Vec<_>>());
        assert_eq!(slice(&s, 2, 1000, 990.0, 1040.0).len(), 20); // clamped at end
    }

    #[test]
    fn v1_and_v2_formats() {
        assert_eq!(range(&json!([100, 50]), false), Some((100.0, 150.0)));
        assert_eq!(range(&json!({"timing": [[100, 150]]}), true), Some((100.0, 150.0)));
        assert_eq!(key_name("30"), Some("KeyA"));
        assert_eq!(key_name("KeyA"), Some("KeyA"));
        assert_eq!(key_name("Nope"), None);
    }
}
