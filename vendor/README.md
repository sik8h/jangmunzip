# Vendored Slint patches (size)

Copies of the crates.io releases below, with unused features removed so
the single EXE stays near 10MB. Registered via `[patch.crates-io]` in
the workspace `Cargo.toml`. The app crate pins `slint = "=1.19.1"`;
re-apply these patches on every Slint upgrade.

| Crate | Version | Change | Measured |
|---|---|---|---|
| i-slint-backend-winit | 1.19.1 | `image-decoders`/`svg` forced features removed from Cargo.toml; OS file drag-and-drop forwarded (`HoveredFile`/`DroppedFile` → `BackendDragEvent` with file paths, cumulative per-file events) | -883,968 B |
| i-slint-renderer-software | 1.19.1 | `path` removed from `std` feature | -145,536 B |

Lost functionality (unused by the current UI): Slint `Image` decoding
(PNG/JPEG/...), SVG rendering, `Path` element rendering.

License: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR
LicenseRef-Slint-Software-3.0, same as upstream. JangmunZip uses the
Royalty-free option; full texts are in each crate's `LICENSES/`
directory. Copyright (c) SixtyFPS GmbH / Slint Developers
<info@slint.dev>. Upstream: https://github.com/slint-ui/slint
