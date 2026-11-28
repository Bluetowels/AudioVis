# Third-party notices

AudioVis itself is released under the MIT License (see `LICENSE`). The programs built from this repository (the Windows installer, the macOS app and the Android app) also contain the third-party components below, each used under its own licence.

## Rust crates

The app is statically linked against the Rust crates listed in `visualiser/Cargo.lock`. Every one is under a permissive licence: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, BSL-1.0, Unlicense, 0BSD or Unicode-3.0, and, for one data crate, CDLA-Permissive-2.0 (below). Where a crate offers a choice, the MIT or Apache-2.0 option is taken. In particular, `self_cell` is used under Apache-2.0, not GPL-2.0, and `r-efi` under MIT or Apache-2.0, not LGPL-2.1.

The full list, with each crate's copyright notice, licence text and any Apache `NOTICE` file, can be generated with [cargo-about](https://github.com/EmbarkStudios/cargo-about):

```powershell
cargo install cargo-about
cd visualiser
cargo about init
cargo about generate about.hbs -o ..\THIRD-PARTY-LICENSES.html
```

### egui-wgpu (modified copy)

`visualiser/vendor/egui-wgpu` is a copy of [egui-wgpu](https://github.com/emilk/egui/tree/main/crates/egui-wgpu) 0.36.2, copyright the egui authors, used under the MIT License or Apache License 2.0. It has been changed for HDR output: it can pick a 16-bit float surface and draws the interface at a set brightness on one. Each change is marked with a comment containing "AudioVis".

### Root certificates (Windows)

The Windows build fetches lyrics over HTTPS with `ureq`, which brings in `webpki-root-certs`: Mozilla's list of trusted root certificates, as published by the Common CA Database. That data is used under the [Community Data License Agreement – Permissive, Version 2.0](https://cdla.dev/permissive-2-0/). AudioVis checks certificates against Windows' own certificate store.

## Fonts

Embedded in the app through egui's `epaint_default_fonts` crate:

| Font | Licence |
|---|---|
| Ubuntu Light | Ubuntu Font Licence 1.0 |
| Hack Regular | MIT, with the Bitstream Vera licence for the glyphs derived from Vera |
| Noto Emoji Regular | SIL Open Font License 1.1 |
| emoji-icon-font | MIT |

The licence texts ship with egui at `crates/epaint_default_fonts/fonts/` (`UFL.txt`, `Hack-Regular.txt`, `OFL.txt` and `emoji-icon-font-mit-license.txt`).

## Windows installer

- The setup program is built with [Inno Setup](https://jrsoftware.org/isinfo.php), copyright Jordan Russell and Martijn Laan.
- It carries the Microsoft Visual C++ Redistributable (`vc_redist.x64.exe`), unmodified, which installs under Microsoft's own licence terms.

## Lyrics

Lyrics are looked up on [LRCLIB](https://lrclib.net) while a track plays, only when "Show lyrics" is on. They remain the copyright of their owners. Nothing in this repository or in the programs built from it contains or redistributes them.

## Trademarks

Korg and nanoKONTROL2 are trademarks of Korg Inc. AudioVis is not affiliated with or endorsed by Korg.
