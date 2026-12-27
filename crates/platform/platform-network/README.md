# telar-platform-network

Whether the system has a network, for the platforms of Telar that run as a process of their own on a desktop system: a
window and a terminal. One call, `watch`, reports it at once and again as it changes.

| System | Asked |
| --- | --- |
| Linux | The desktop portal's `NetworkMonitor`, with the `portal` feature |
| Windows | `NotifyNetworkConnectivityHintChange`, since Windows 10 version 2004 |
| macOS | The Network framework's path monitor |

Where the system has nobody to ask, nothing is reported and the application's connection stays `Unknown`.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-platform-network>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
- What each target reports: [`docs/targets.md`](https://github.com/AdrielGBM/telar/blob/main/docs/targets.md)
