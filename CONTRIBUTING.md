# Changing Taranga

Read [docs/DESIGN.md](docs/DESIGN.md) first; it is short.

```
cargo fmt --all
cargo test --workspace
cargo build --release
```

- Logic goes in `core` or `paint`, with a test. Those two crates allow no `unsafe` and run on any system.
- Nothing may run while nothing happens. After touching timers or animation, check the CPU time of an idle copy.
- Anything near the taskbar must survive `taskkill /F` at any moment.
- New dependencies need a reason and an open-source licence.

When you report a problem, say your Windows version (`winver`), display scaling, and add `%APPDATA%\Taranga\crash.txt`
if there is one.
