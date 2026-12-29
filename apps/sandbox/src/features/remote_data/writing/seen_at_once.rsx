[logic]
use telar::remote::{Changed, Drafts, RunId};

use crate::features::remote_data::server::{self, ServerError};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Shopping;

impl Fetch for Shopping {
    type Data = Vec<String>;
    type Error = ServerError;

    async fn fetch(self) -> Result<Vec<String>, ServerError> {
        server::items().await
    }
}

#[derive(Clone)]
struct AddItem {
    name: String,
}

impl Mutate for AddItem {
    type Output = ();
    type Error = ServerError;

    async fn send(self, _run: RunId) -> Result<(), ServerError> {
        server::add_item(self.name).await
    }

    fn changes(&self, _: Result<&(), &ServerError>, changed: &mut Changed) {
        changed.all::<Shopping>();
    }

    fn draft(&self, drafts: &mut Drafts) {
        let name = self.name.clone();
        drafts.edit(Shopping, move |items| items.push(name.clone()));
    }
}

let shopping = remote(|| Shopping);
let add = mutation::<AddItem>();
let refused = signal(String::new());
add.on_settled(move |outcome| {
    if outcome.is_err() {
        refused.set(String::from(
            "The server refused one, and it is gone from the list",
        ));
    }
});
let refuses_bread = signal(false);
effect(move || server::refuse(refuses_bread.get().then_some("Bread")));
let add_one = move |name: &'static str| {
    Handler::from(move |_: Press| {
        refused.set(String::new());
        add.run(AddItem {
            name: name.to_owned(),
        });
    })
};

[view]
col gap:12
    if let RemoteState::Ready(items) = $shopping
        for item in $items key item.clone()
            text "{$item}" font_size:14 color:$theme.ink
    else
        spinner label:"Loading"
    text "{add.pending().len()} on their way" font_size:13 color:$theme.muted
    row gap:10
        button label:"Add bread" on_press:(add_one("Bread"))
        button label:"Add eggs" on_press:(add_one("Eggs"))
    switch label:"The server refuses bread" selected:refuses_bread
    text "{$refused}" font_size:13 color:$theme.ink
