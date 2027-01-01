//! An application that signs a person in, as somebody using it meets it: what a run keeps the next one finds.

use std::sync::Arc;

use telar::testing::{PlayResult, Visitor, by_role};
use telar::{
    App, Color, Container, LayoutItem, LayoutStyle, RectStyle, Role, RwSignal, StyledContainer,
    Text, TextStyle, box_item, signal, spawn_future,
};
use telar_secrets::{Secret, SecretBytes, SecretError, SecretStore, set_secret_store};

const TOKEN: Secret<String> = Secret::new("session.token", 1);

struct Account;

impl App for Account {
    fn root(&self) -> Box<dyn LayoutItem> {
        let said = signal(String::from("Opening your session"));
        spawn_future(TOKEN.read(), move |found| {
            said.set(match found {
                Ok(token) => format!("Signed in with {}", *token),
                Err(error) => error.to_string(),
            });
        });
        let sign_in = button("Sign in", move || {
            answer(
                TOKEN.keep(&"a token".to_owned()),
                said,
                "Signed in with a token",
            );
        });
        let sign_out = button("Sign out", move || {
            answer(TOKEN.forget(), said, "Signed out");
        });
        let shown = label(move || said.get());
        box_item(Container::new(LayoutStyle::new(), vec![shown, sign_in, sign_out]).unwrap())
    }
}

fn answer(
    asked: impl Future<Output = Result<(), SecretError>> + 'static,
    said: RwSignal<String>,
    done: &'static str,
) {
    spawn_future(asked, move |outcome| {
        said.set(outcome.map_or_else(|error| error.to_string(), |()| done.to_owned()));
    });
}

fn label(text: impl Fn() -> String + 'static) -> Box<dyn LayoutItem> {
    let ink = || TextStyle::new(14.0, Color::BLACK);
    box_item(Text::new(text, LayoutStyle::new(), ink).unwrap())
}

fn button(name: &'static str, on_press: impl Fn() + 'static) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![label(move || name.to_owned())],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(move |_| on_press()),
    )
}

fn press(visitor: &mut Visitor, name: &str) -> PlayResult {
    visitor.click(by_role(Role::Button).named(name))?;
    visitor.finish_tasks()
}

#[test]
fn a_person_stays_signed_in_from_one_run_to_the_next_until_they_sign_out() -> PlayResult {
    let mut first = Visitor::of(Account)?;
    first.expect_text("Opening your session")?;
    first.finish_tasks()?;
    first.expect_text("nothing is kept under this key")?;
    press(&mut first, "Sign in")?;
    first.expect_text("Signed in with a token")?;
    drop(first);

    let mut second = Visitor::of(Account)?;
    second.finish_tasks()?;
    second.expect_text("Signed in with a token")?;
    press(&mut second, "Sign out")?;
    second.expect_text("Signed out")?;
    drop(second);

    let mut third = Visitor::of(Account)?;
    third.finish_tasks()?;
    third.expect_text("nothing is kept under this key")
}

#[test]
fn a_store_that_refuses_is_said_to_the_person() -> PlayResult {
    struct Refusing;
    impl SecretStore for Refusing {
        fn name(&self) -> String {
            "refusing".to_owned()
        }
        fn read(&self, _key: &str) -> Result<SecretBytes, SecretError> {
            Err(SecretError::Refused)
        }
        fn keep(&self, _key: &str, _secret: &SecretBytes) -> Result<(), SecretError> {
            Err(SecretError::Refused)
        }
        fn forget(&self, _key: &str) -> Result<(), SecretError> {
            Err(SecretError::Refused)
        }
    }
    set_secret_store(Arc::new(Refusing));
    let mut visitor = Visitor::of(Account)?;
    visitor.finish_tasks()?;
    visitor.expect_text(&SecretError::Refused.to_string())
}
