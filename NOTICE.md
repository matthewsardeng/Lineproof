# Third-Party Notices

Lineproof is licensed under the GNU General Public License v3.0 or later (`GPL-3.0-or-later`). See [LICENSE](./LICENSE) for the full license text.

Lineproof includes zero analytics, zero crash beacons, and zero external CDN requests in both the live UI and offline A4 HTML/PDF exports.

## Rust Backend & Desktop Dependencies

Declared across [Cargo.toml](./Cargo.toml), [crates/lineproof-core/Cargo.toml](./crates/lineproof-core/Cargo.toml), [crates/lineproofd/Cargo.toml](./crates/lineproofd/Cargo.toml), and [src-tauri/Cargo.toml](./src-tauri/Cargo.toml):

- **axum** (`0.8`): HTTP server and routing (`MIT`)
- **chrono** (`0.4`): Timestamps and UTC formatting (`MIT OR Apache-2.0`)
- **clap** (`4`): Command-line argument parsing (`MIT OR Apache-2.0`)
- **getrandom** (`0.2`): OS cryptographic randomness for local pairing tokens (`MIT OR Apache-2.0`)
- **rusqlite** (`0.32`, bundled SQLite): Local embedded database storage (`MIT`; SQLite is Public Domain)
- **rust-embed** (`8`): Static asset embedding into `lineproofd` (`MIT`)
- **serde** / **serde_json** (`1`): Serialization and canonical record encoding (`MIT OR Apache-2.0`)
- **sha2** (`0.10`): SHA-256 hash-chain integrity proofs (`MIT OR Apache-2.0`)
- **subtle** (`2`): Constant-time bearer token verification (`BSD-3-Clause`)
- **tauri** (`2`): Native cross-platform desktop shell and system tray (`MIT OR Apache-2.0`)
- **thiserror** (`2`): Error definitions (`MIT OR Apache-2.0`)
- **tokio** / **tokio-stream** (`1` / `0.1`): Async runtime, probing timers, and SSE streams (`MIT`)

## Frontend & Local Typography

Declared in [ui/package.json](./ui/package.json):

- **React** / **React DOM** (`19`): User interface rendering (`MIT`)
- **Tailwind CSS** (`4`): Styling utilities (`MIT`)
- **Vite** (`6`): Frontend build tooling (`MIT`)
- **Vitest** (`3`) and **Testing Library** (`16`): Unit and component testing (`MIT`)
- **Plus Jakarta Sans** (`@fontsource-variable/plus-jakarta-sans`): Bundled locally (`OFL-1.1`)
- **JetBrains Mono** (`@fontsource-variable/jetbrains-mono`): Bundled locally (`OFL-1.1`)
