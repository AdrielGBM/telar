# Keeping someone signed in

A token, a password or a key an application needs again the next time it runs goes where the system keeps such things,
never in its preferences, which are a plain file anyone who copies the disk can read. That is a plugin, `telar-secrets`:

```sh
cargo add telar-secrets
```

It works in a window, in a terminal and on Android, and does not build for a browser: see [In a browser](#in-a-browser).

## Sign in, stay signed in, sign out

A secret is declared once, as a constant that ties together its key, its type and a version, as a
[preference](user-preferences.md) is. Reading it, keeping it and forgetting it are futures, since the system may have to
ask the person first:

```rsx
[logic]
use telar_secrets::{Secret, SecretError, SecretValue};

const TOKEN: Secret<String> = Secret::new("session.token", 1);

#[derive(Clone, PartialEq)]
enum Session {
    Opening,
    SignedOut,
    SignedIn(SecretValue<String>),
}

fn token_for(password: String) -> String {
    format!("token of {} letters", password.len())
}

let session = signal(Session::Opening);
let notice = signal(None::<String>);
let password = signal(String::new());

spawn_future(TOKEN.read(), move |found| match found {
    Ok(token) => session.set(Session::SignedIn(token)),
    Err(error) => {
        if error != SecretError::NothingKept {
            notice.set(Some(format!("You have to sign in again: {error}.")));
        }
        session.set(Session::SignedOut);
    }
});

let sign_in = Handler::from(move |_: Press| {
    let typed = password.peek();
    password.set(String::new());
    spawn_task(
        move || token_for(typed),
        move |token| {
            spawn_future(TOKEN.keep(&token), move |kept| {
                if let Err(error) = kept {
                    notice.set(Some(format!("You are signed in until you close this: {error}.")));
                }
                session.set(Session::SignedIn(token.into()));
            });
        },
    );
});

let sign_out = Handler::from(move |_: Press| {
    spawn_future(TOKEN.forget(), move |forgotten| {
        if let Err(error) = forgotten {
            notice.set(Some(format!("This device still remembers you: {error}.")));
        }
        session.set(Session::SignedOut);
    });
});

[view]
col gap:12
    if let Some(notice) = $notice
        text "{$notice}"
    match $session
        Session::Opening
            spinner label:"Opening your session"
        Session::SignedOut
            text_input label:"Password" value:password secret:true
            button label:"Sign in" on_press:(sign_in)
        Session::SignedIn(_)
            button label:"Sign out" on_press:(sign_out)
```

- **Each one starts as it is asked for**, on a worker thread, and goes on to its end even if nobody waits for its future.
  They are done in the order they were asked for, so a sign-out asked for after a sign-in also comes after it.
- **What is done with the answer goes with the component that asked**, as [background work](background-work.md) does. The
  page changes here once the system answered: changed before, it would take the button, and what the button had to say
  of an error, with it.
- **Reading may take as long as a person does**: a locked store asks for its password, and the future answers once they
  have typed it. Show that the session is opening rather than a page for somebody signed out.
- **What is read is a `SecretValue<T>`**, which is used as the `T` it holds, prints as `SecretValue(hidden)` and cannot
  be put in a preference. `into_inner()` takes the value out.
- **Signing out is two things**: forget the token here, and tell the server it is no longer good.

Any type with `serde`'s `Serialize` and `Deserialize` can be a secret, a struct of your own included. Written as JSON it
may take up to 16 KiB, on every system. Bytes are best kept as Base64 in a `String`, since JSON writes a `Vec<u8>` as a
list of numbers.

## What can go wrong, and what to do

| `SecretError` | What happened | What to do |
| --- | --- | --- |
| `NothingKept` | They never signed in here, or signed out | Show the sign-in page |
| `Refused` | They said no when the system asked, or the store is locked and there is nobody to ask | Go on signed out, and read again only when they ask for it: each time asks them again |
| `NoStore(why)` | This system has no store: a Linux desktop with no Secret Service, a server nobody is logged in to | Say so, and keep the session for this run alone |
| `Unreadable { version }` | There is something under the key, of a version that [nothing migrates](#when-what-is-kept-changes-shape), or that something else wrote | Ask them to sign in, which replaces it |
| `TooLarge { size, limit }` | It takes more than 16 KiB | Keep what it stands for, not the whole |
| `Failed(why)` | Anything else, in the system's words | Say so |

Nothing falls back to a file when there is no store. An application that prefers to go on can keep its secrets in memory
until it closes, having said so:

```rust
use std::sync::Arc;
use telar_secrets::{MemorySecrets, set_secret_store};

set_secret_store(Arc::new(MemorySecrets::default()));
```

Something else than the system's store, a company's vault among others, is a `SecretStore` of your own put in place the
same way.

## When what is kept changes shape

Raise the version when the type is written as something else, and read what the last one kept in the function handed to
`migrate`. It gets the version the secret was written as and its JSON, or `None` and the text as it is where something
else than a `Secret` wrote it, and what it answers is kept as the new version:

```rust
use serde::{Deserialize, Serialize};
use telar_secrets::Secret;

#[derive(Serialize, Deserialize)]
struct Session {
    token: String,
    account: Option<String>,
}

/// The token alone until version 2.
const SESSION: Secret<Session> = Secret::new("session", 2).migrate(|version, text| match version {
    Some(1) => Some(Session {
        token: serde_json::from_str(text).ok()?,
        account: None,
    }),
    _ => None,
});
```

Without one, what an older version kept is `Unreadable` and stays where it is until the next `keep` or `forget`.

## Where it is kept

Under the application's id and the secret's key, so two applications never meet. The id is the one of
[`AppIdentity`](targets.md#desktop): changing it leaves every secret behind, and an application without one of its own
should name one before it keeps any, which a warning in its log says too.

| System | The store | What the person sees |
| --- | --- | --- |
| Linux | The Secret Service of their session: whichever keyring or password manager answers there. A keyring is made where they have none | It may ask for the keyring's password, or for a new one. The entry is called after the id and the key |
| macOS | Their login keychain | It asks before it hands the entry to an application signed by somebody else than the one that kept it. One built on your own machine and not signed counts as another each time it is built |
| Windows | The credential manager, for this machine alone | Nothing. A large secret takes several entries |
| Android | A file of the application's own, sealed with a key the keystore never hands over | Nothing. It is left out of backups, which the key does not travel in, and goes with the application |

Except on Android, what is kept stays when the application is uninstalled: offer to sign out first.

A terminal application reads and keeps the same secrets as a desktop one with the same id. Over a connection to another
machine there may be no session to ask in, which answers `NoStore` or `Refused`.

An embedded guest keeps its secrets under the id of its host, so two guests of one host that use a key share it.

## What is protected, and what is not

- **From other people and from whoever takes the disk**: what is kept is encrypted by the system, with the person's own
  password behind it or the device's own hardware where it has it.
- **Not from what the same person runs.** On Linux and Windows another program of theirs can ask the store for it.
- **Not from a look at the memory of the running application.** The text the crate writes and reads is cleared once used.
  Your value is yours to copy, and the system's own client makes copies on the way, and neither is cleared.
- **Never printed**: not by `Debug`, not in an error, not in a log line and not in the devtools, which list each secret
  asked for, how that went, and a button to forget it.

## In a test and in a preview

Neither reaches the system: what they keep stays in memory, each test with its own, and a
[`Visitor`](testing.md) that opens the application again finds what the last one kept, as another run does. A page
written ahead of time finds nothing. `set_secret_store` puts a store that refuses, or has nothing, in place to see what
the application does then.

## In a browser

`telar-secrets` does not build for `wasm32`. A page has nowhere to keep a secret that its own scripts, and any script
somebody gets into it, cannot read. Have the server set the session as a cookie with `HttpOnly`, `Secure` and
`SameSite`: the browser keeps it, sends it with each request, and shows it to no script.

An application that is built for both depends on the crate only where it builds, and keeps the code that names it behind
the same condition:

```toml
# Cargo.toml
[target.'cfg(not(target_arch = "wasm32"))'.dependencies]
telar-secrets = "0.2.6"
```
