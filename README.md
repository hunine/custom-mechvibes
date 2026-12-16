# custom-mechvibes

Plays mechanical keyboard and mouse sounds as you type. Supports Mechvibes v1 and v2 sound packs
(key-up sounds and mouse packs included).

## Usage

```
custom-mechvibes [PACK] [VOLUME 0.0-1.0] [MOUSE_PACK] [--surround [--trackpad]]
```

- `PACK`: folder name inside `./packs`, or a path to a pack (`config.json`). Default: the first keyboard pack in `./packs`.
- `VOLUME`: default `0.8`.
- `MOUSE_PACK`: a v2 pack with `"soundpack_type": "Mouse"`. Default: the first one in `./packs`.
- Flags can go anywhere on the command line; positional arguments keep their order.

With `make`: `make run PACK=orange-deluxe VOL=0.8 FLAGS="--surround"`.

macOS: grant Accessibility / Input Monitoring to your terminal, or keys are not detected.

## Surround (optional, use headphones)

Off by default: sounds play as normal stereo. Add `--surround` to pan each sound left/right by where
the key sits on the keyboard (`A` in the left ear, `L` in the right, `Space` in the middle).

```
cargo run --release                           # default sound
cargo run --release -- --surround             # pan; mouse sounds on the right
cargo run --release -- --surround --trackpad  # pan; mouse/trackpad sounds in front, a bit louder than keys
```

- The app cannot tell a trackpad from a mouse, so choose with `--trackpad` (only works with `--surround`).
- This is left/right panning plus a small volume difference, not true 3D audio.
- Turn off OS spatial audio (AirPods Spatial Audio, Windows Sonic/Atmos) while testing, or it stacks on top.
- Tuning constants are in `src/main.rs`: `PAN_WIDTH`, `KEY_GAIN`, `MOUSE_X`, `TRACKPAD_X`.
- Tested on macOS only.

## Sound packs

Put packs in `./packs`. A v2 definition may add `"volume": 0.0-2.0` to scale one sound (our extension).
