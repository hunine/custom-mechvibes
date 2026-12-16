# Just customizing Mechvibes in my own style

A tiny Rust remix of [Mechvibes](https://mechvibes.com/). Unofficial, just for fun.

Plays mechanical keyboard and mouse sounds as you type. Supports Mechvibes v1 and v2 sound packs
(key-up sounds and mouse packs included).

## Usage

```
make run                                              # default pack, default sound
make run PACK=orange-deluxe VOL=0.8                   # pick a pack and volume
make run MOUSE=gateron-g-pro-red-mouse                # pick a mouse pack
make run FLAGS="--surround"                           # surround panning (see below)
make run FLAGS="--surround --trackpad"
make packs                                            # list packs in ./packs
```

- `PACK`: folder name inside `./packs`. Default in the Makefile: `rainy75-kailh-cocoa`.
- `VOL`: `0.0+` (above 1.0 boosts, may clip), default `1.5`.
- `MOUSE`: a v2 pack with `"soundpack_type": "Mouse"`. Default: the first one in `./packs`.
- `FLAGS`: extra flags, see below.

macOS: grant Accessibility / Input Monitoring to your terminal, or keys are not detected.

Without `make`:

```
cargo run --release -- [PACK] [VOLUME] [MOUSE_PACK] [--surround [--trackpad]]
```

`PACK` can also be a path to a pack folder (with `config.json`). Flags can go anywhere; positional arguments keep their order.

## Surround (optional, use headphones)

Off by default: sounds play as normal stereo. Add `--surround` to pan each sound left/right by where
the key sits on the keyboard (`A` in the left ear, `L` in the right, `Space` in the middle).

```
make run                                  # default sound
make run FLAGS="--surround"               # pan; mouse sounds on the right
make run FLAGS="--surround --trackpad"    # pan; mouse/trackpad sounds in front, a bit louder than keys
```

- The app cannot tell a trackpad from a mouse, so choose with `--trackpad` (only works with `--surround`).
- This is left/right panning plus a small volume difference, not true 3D audio.
- Turn off OS spatial audio (AirPods Spatial Audio, Windows Sonic/Atmos) while testing, or it stacks on top.
- Tuning constants are in `src/main.rs`: `PAN_WIDTH`, `KEY_GAIN`, `MOUSE_X`, `TRACKPAD_X`.
- Tested on macOS only.

## Sound packs

Put packs in `./packs`. A v2 definition may add `"volume": 0.0-2.0` to scale one sound (our extension).

## Credits

The idea, the sound pack format and the packs come from [Mechvibes](https://mechvibes.com/) by [hainguyents13](https://github.com/hainguyents13/mechvibes). Each pack belongs to its own author.

## License

[MIT](LICENSE). Sound packs are not included and keep their own authors' licenses.
