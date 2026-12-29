#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;

type State = RemoteState<Rc<Vec<u8>>, u16>;

#[test]
fn two_arrivals_are_equal_only_when_they_are_one() {
    let data = Rc::new(vec![1]);
    assert_eq!(State::Ready(Rc::clone(&data)), State::Ready(data));
    assert_ne!(
        State::Ready(Rc::new(vec![1])),
        State::Ready(Rc::new(vec![1]))
    );
}

#[test]
fn a_status_drops_the_data_and_words_the_error() {
    let words = |code: &u16| format!("Error {code}");
    assert_eq!(State::Idle.status(words), RemoteState::Idle);
    assert_eq!(State::Loading.status(words), RemoteState::Loading);
    let ready = State::Ready(Rc::default());
    assert_eq!(ready.status(words), RemoteState::Ready(()));
    let failed = RemoteState::Failed(String::from("Error 404"));
    assert_eq!(State::Failed(404).status(words), failed);
}
