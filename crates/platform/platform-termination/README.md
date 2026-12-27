# telar-platform-termination

Whether the system asks the process to end, for the platforms of Telar that run as a process of their own on a desktop
system: a window and a terminal. One call, `watch`, reports each request until what it returns is dropped, so the event
loop can end the ordinary way.

| System | Heard |
| --- | --- |
| Linux, macOS | SIGHUP, SIGINT and SIGTERM, each only where the program neither handles nor ignores it |
| Windows | Ctrl+C, Ctrl+Break, the console closing and the session ending |

A session that ends on macOS is not heard here: it asks the application to quit, which a window's event loop answers.


**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-platform-termination>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
- When each target ends: [`docs/targets.md`](https://github.com/AdrielGBM/telar/blob/main/docs/targets.md)
