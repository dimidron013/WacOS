# [Beta] AuthUX unlock layout and account selection for WacOS build-71

This source-only series targets `AuthUX-source-35f6109.tar.gz` from the [build-71 release](https://github.com/renzyxreal/WacOS/releases/tag/build-71). AuthUX is distributed separately from the WacOS Rust workspace.

Archive SHA-256 `d910573f8ffe2b855df6da295c09cb6e0cbaa0a7388086a4bc6d293f7b8ceaf9`

## Changes

- Fit the input field within the available area and show it on the active unlock view. Keep F6 for changing methods.
- Handle delayed field creation and redraws with Windows Hello active.
- Respect explicit account switching and ignore stale UI callbacks. Recover the selected tile during local unlock.

The sign-in UI is experimental. A failure here can prevent access to the desktop. Use an isolated test system with a recovery path. Real hardware still needs repeated lock, Hello and switch-user testing.

## Offline verification

Apply patches 01 through 08 in order at the root of the extracted archive with `git -c core.autocrlf=false -c core.whitespace=cr-at-eol apply <patch>`. The original line endings matter. All 15 affected files matched the tested source after replay.

The eight offline test programs cover layout, delayed rendering, method switching, Hello visibility, list recovery and account selection. For the test fixtures, run `python -B extract.py <path-to-consolelogon/lib>` in `tests`. Compile each test separately in a Visual Studio x64 developer prompt with `cl /W4 /WX /utf-8 /EHsc /std:c++20 /I <path-to-consolelogon/lib> <test>.cpp /link dwrite.lib user32.lib`.

## Credits and license

[AuthUX](https://github.com/world-windows-federation/AuthUX) by the World Windows Federation and contributors is based on [ConsoleLogon](https://github.com/world-windows-federation/ConsoleLogon). The macOS-style sign-in UI was developed for WacOS. See `dist-wacos/CREDITS.txt` in the original archive. The AuthUX patches and test sources in this directory are distributed under [GPL v3.0](LICENSE).
