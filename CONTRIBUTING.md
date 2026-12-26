# Contributing to Windows Flow

Everyone is welcome: bug reports, ideas, words, pictures and code all count. This page is all the rules there are.

## Reporting a problem

Look through the [issues](../../issues) first, then open a new one with the form. Say your Windows version (`winver`),
display scaling, and add `%APPDATA%\Windows Flow\crash.txt` if there is one. For a security problem, do **not** open an
issue; see [SECURITY.md](SECURITY.md).

## Suggesting something

Open an issue before writing much code, so nobody works for nothing. It fits if it brings Windows closer to the feel of
macOS, costs nothing while idle, and needs no administrator rights. It does not fit if it changes system files, collects
data, or copies Apple's or anyone else's artwork.

## Changing the code

Read [docs/DESIGN.md](docs/DESIGN.md); it is short. You need Windows 10 or 11 and [Rust](https://rustup.rs).

1. Fork the repository and make a branch.
2. Make one change. Two changes are two pull requests.
3. Before you push:

   ```
   cargo fmt --all
   cargo test --workspace
   cargo build --release
   ```

4. Try it on a real desktop, not only in tests. The checks also run `tools/try.ps1` on a Windows machine; if you add
   something people can see, add it to `tools/scenes.ps1`.
5. Open a pull request and fill in the form. The checks must pass.

New here? Look for issues marked `good first issue`. `crates/core` and `crates/paint` also build and test on Linux and
macOS, so you can start there without Windows.

### Rules for code

- Logic goes in `core` or `paint`, with a test. Those two crates allow no `unsafe`.
- **Nothing runs while nothing happens.** After touching timers, hooks or animation, check the CPU time of an idle copy.
- **The drawing thread never waits.** Slow calls go to `worker.rs`.
- **Whatever we change in Windows we give back**, also after `taskkill /F` at any moment: write a note first, and let the
  guard undo it. The taskbar and the minimise animation are examples.
- Programs keep their own icons, unchanged.
- New dependencies need a reason and a licence that goes with the GPL.
- Say why in the commit message; the code already says what.
- AI tools are fine. You must understand and have tried what you send, as with code you typed yourself.

## How changes get in

The maintainer, [Santosh Managuli](https://github.com/santoshmanaguli), reviews and merges. Expect a first answer within
about a week; a friendly reminder after that is fine. When people disagree, the design rules decide, then the maintainer.

Every merge that changes the program is released and **reaches people's computers by itself within hours**. So nobody
pushes to `main` directly, and changes to `update.rs`, `release.rs`, `taskbar.rs` or `.github/` are looked at with
special care.

## Licence

Windows Flow is under the [GPL, version 3 or later](LICENSE). By sending a change you agree that it is published under the
same licence, and you confirm that you wrote it or have the right to send it. You keep your copyright, and there is
nothing to sign.

Please also follow the [code of conduct](CODE_OF_CONDUCT.md).
