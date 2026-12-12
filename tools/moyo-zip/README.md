# Arke Moyo ZIP

Unofficial AGPL-3.0 modification of Koimsurai/Arke. The original license and notices
apply. Read-only browsing is adapted from
[tichdog/ArkeRu, cf21c281](https://github.com/tichdog/ArkeRu/commit/cf21c281def35e6ccf3ab00e38e7a3430648bf9e).

- ZIP double-click or Enter shows a read-only folder. It does not extract files.
- Open an entry to extract only that file into the system temporary directory.
- **すべて展開… / Extract All…** keeps subfolders, can choose a destination, and
  optionally shows the results. Existing files are skipped, not overwritten.
- New browsing is for ZIP, not 7z/RAR. Encrypted entries are not supported in the
  new flow; the existing password-capable archive extraction menu remains.

## Separate portable build on Windows

Run cargo build --locked -p arke-app --bin arke --profile release-fast on a machine
with Arke's Rust and MSVC requirements. Copy target/release-fast/arke.exe into a new
folder as ArkeMoyo.exe and put an empty portable.txt next to it. Keep them together
to isolate settings and instance routing. Do not use the upstream release feed.

Before changing defaults, try passing a ZIP with spaces and Japanese in its filename
directly to ArkeMoyo.exe, both with the app closed and with it running. Also use the
in-app list. Check both checkbox states, a custom destination, cancel, and existing files.

For Chrome, choose ArkeMoyo.exe in Windows Open with, or run Register-Zip.ps1 with -Exe
pointing at the portable copy, then choose Arke Moyo ZIP for .zip. The script does not
change your default. Click the downloaded filename in Chrome, not its folder icon.
Restore your preferred default before removing the portable copy. The script's
-Unregister switch removes its optional registration.
