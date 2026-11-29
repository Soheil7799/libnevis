# libnevis

A Markdown and text editor for [GPUI](https://www.gpui.rs) apps, with right-to-left (Persian,
Arabic) text and IME, Live Preview, a rendered view, find and replace, completion and spell
checking. It is the editor of [nevis](https://github.com/Soheil7799/nevis) and of loom.

- [`libnevis/`](libnevis): the library. Its [README](libnevis/README.md) says how to depend
  on it, and [CHANGELOG](libnevis/CHANGELOG.md) what each version changed.
- [`core/`](core): nevis-core, the toolkit-free Markdown, diagram and theme code it builds on.
- [`vendor/`](vendor): Zed's GPUI crates and cosmic-text, with the patches libnevis needs
  for right-to-left text and long paragraphs ([PATCHES.md](vendor/PATCHES.md)). Until those
  are in Zed's and cosmic-text's releases, libnevis is not on crates.io: depend on a tag of
  this repository.

```sh
cargo test -j4 -p libnevis -p nevis-core
cargo run -p libnevis --example embed -- some.md
```

Releases are tags: `v0.1.0`, `v0.1.1`, …

Licences: MIT (`LICENSE-MIT`), with parts adapted from Zed's GPUI and gpui-component under
Apache-2.0 (`LICENSE-APACHE`); the vendored crates keep their own licences, and the bundled
fonts are under the SIL Open Font License (`libnevis/fonts/`).
