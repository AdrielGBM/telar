use std::cell::RefCell;
use std::rc::Rc;

use reactive_core::{effect, reset_runtime};

use super::*;

#[test]
fn coming_back_is_a_return_and_what_changes_without_coming_back_is_not() {
    reset_runtime();
    let before = peek_app_returns();
    set_app_attention(AppAttention::Focused);
    set_app_attention(AppAttention::Visible);
    set_app_attention(AppAttention::Hidden);
    set_app_attention(AppAttention::Visible);
    assert_eq!(peek_app_returns(), before);

    set_app_attention(AppAttention::Focused);
    assert_eq!(peek_app_returns(), before + 1);
    set_app_attention(AppAttention::Focused);
    assert_eq!(peek_app_returns(), before + 1);
}

#[test]
fn hidden_and_shown_in_one_batch_is_one_return() {
    reset_runtime();
    let before = peek_app_returns();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    effect(move || sink.borrow_mut().push(use_app_returns()));

    batch(|| {
        set_app_attention(AppAttention::Hidden);
        set_app_attention(AppAttention::Focused);
    });

    assert_eq!(*seen.borrow(), [before, before + 1]);
    assert_eq!(peek_app_attention(), AppAttention::Focused);
}

#[test]
fn a_surface_with_an_attention_of_its_own_counts_its_own_returns() {
    reset_runtime();
    let before = peek_app_returns();
    let surface = (AppAttentionContext::new(), AppReturnsContext::new());
    let within = |f: &mut dyn FnMut()| surface.0.with_entered(|| surface.1.with_entered(&mut *f));

    within(&mut || {
        set_surface_app_attention(Some(AppAttention::Hidden));
        set_surface_app_attention(Some(AppAttention::Focused));
        assert_eq!(peek_app_returns(), before + 1);
    });
    assert_eq!(peek_app_returns(), before, "the application's stays");

    set_app_attention(AppAttention::Hidden);
    within(&mut || {
        assert_eq!(peek_app_attention(), AppAttention::Focused);
        set_surface_app_attention(None);
        assert_eq!(peek_app_attention(), AppAttention::Hidden);
        assert_eq!(peek_app_returns(), before);
    });
    set_app_attention(AppAttention::Focused);
}

#[test]
fn a_guest_takes_the_count_of_its_host_with_the_attention() {
    reset_runtime();
    mirror_app_attention(AppAttention::Visible, 7);
    assert_eq!(peek_app_attention(), AppAttention::Visible);
    assert_eq!(peek_app_returns(), 7);
    mirror_app_attention(AppAttention::Focused, 9);
    assert_eq!(peek_app_returns(), 9);
}
