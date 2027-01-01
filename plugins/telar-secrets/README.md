# telar-secrets

Secrets for Telar, kept where the system keeps them: the Secret Service on Linux, the keychain on macOS, the
credential manager on Windows and the keystore on Android.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**An application depends on this crate directly**, alongside the [`telar`](https://crates.io/crates/telar)
facade, which keeps preferences and knows nothing of secrets.

```toml
# Cargo.toml
telar-secrets = "0.2.6"
```

```rust
use telar_secrets::{Secret, SecretError};

const TOKEN: Secret<String> = Secret::new("session.token", 1);

spawn_future(TOKEN.read(), move |found| match found {
    Ok(token) => session.set(Some(token)),
    Err(SecretError::NothingKept) => session.set(None),
    Err(error) => notice.set(Some(error.to_string())),
});
```

`read`, `keep` and `forget` are futures of work that runs off the UI thread, because the system may ask the person first.
Their error tells apart nothing kept, a person who said no and a system with no store, and **nothing is ever written to a
plain file instead**. What is read does not print its value, and neither do the errors, the log or the devtools.

[docs/secrets.md](https://github.com/AdrielGBM/telar/blob/main/docs/secrets.md) goes through signing in, staying signed in
and signing out, what each system shows the person, and what is protected and what is not.

It works the same in a window, in a terminal and on Android. **It does not build for a browser**, where a session belongs
in a cookie the page cannot read. What a test or a preview keeps stays in memory.

It ships no `.rsx` tags, so there is nothing to add to `telar.toml`.

Keep it on the same version as `telar`: the same lockstep `telar` and `telar-macros` already have, and for the same
reason.

- API documentation: <https://docs.rs/telar-secrets>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
