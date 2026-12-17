# [Beta] NekoDrop setup on 32-bit Windows

This patch targets the NekoDrop code from Badalemo's [WacOS PR #762](https://github.com/renzyxreal/WacOS/pull/762), revision `32855da960425402322a57caa5c1fa39295b7299`. It is intended for that contribution under the [WacOS license](../../LICENSE). The file it changes is absent from build-71 main.

Copy the process handle from the packed `SHELLEXECUTEINFOW` into an aligned local before checking it on x86. Use the same handle for waiting, reading the exit code and cleanup.

## Verification

The patch reproduces the tested source tree when applied to that revision. The common library compiled for Windows x86 and x64, with nine offline NekoDrop tests passing on each target. These tests cover parsing and state handling. The elevated setup path, service and file transfers still need end-to-end testing.
