# Notepad. Search

Adapted under the [MIT license](LICENSE-MIT) from [WinRust v0.9.0](https://github.com/HuhDept/WinRust/tree/b2ee254914cfebaad4c1947e008626592fca28b8/plugins/rust-search) and the matching common library. Copyright (c) 2026 Lemxy. The executable includes the license in its third-party notices.

The Windows search card runs on its own message thread. The editor sends a snapshot of Quick Access names, groups and usage. Matches appear before the delayed app and file results. The editor receives launches and requests to add shortcuts through queues and remains responsible for saving Quick Access.

The existing WinRust drive index is queried when present. The optional user-folder index is memory-only, skips reparse points, UNC paths and .git directories, and stops at 200,000 entries. It can be rebuilt from the search settings. Opening the card after two minutes also triggers a background refresh. Content queries use the same extraction code for local and service results. Optional Windows IFilter support is loaded in a child process.

The integration does not install a system service, replace the Windows shell, change Windows Search, install third-party scripts or perform registry cleanup. Search pins, usage and history are separate from WinRust's. File removal requests confirmation and uses the Recycle Bin.

Run the search unit tests on Windows with `cargo test -p notepad-search --locked --lib`. Run the interactive window smoke test separately on a test desktop with `cargo test -p notepad-search --locked --lib bridge::tests::native_popup -- --ignored --test-threads=1 --nocapture`.
