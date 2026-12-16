# Usage: make run [PACK=<folder in packs/>] [VOL=0.0-1.0] [MOUSE=<mouse pack in packs/>] [FLAGS=--surround --trackpad]
PACK  ?= rainy75-kailh-cocoa
MOUSE ?=
VOL  ?= 1.0
FLAGS ?=

.PHONY: run build test install packs

run:
	cargo run --release -q -- $(PACK) $(VOL) $(MOUSE) $(FLAGS)

build:
	cargo build --release

test:
	cargo test

# puts `custom-mechvibes` on PATH (~/.cargo/bin) so it runs from anywhere
install:
	cargo install --path .

packs:
	@ls packs
