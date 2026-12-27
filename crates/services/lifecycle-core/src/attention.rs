//! Whether anybody is looking at the application, and how many times they came back to it.

use platform_core::AppAttention;
use reactive_core::batch;

reactive_core::surface_scoped! {
    /// The active surface's own attention, in place of the application's while it has one.
    scoped attention: AppAttention = AppAttention::Focused;
    context AppAttentionContext;
}

reactive_core::surface_scoped! {
    /// How many times somebody came back to the active surface, in place of the application's count while its attention is its own.
    scoped returns: u64 = 0;
    context AppReturnsContext;
}

fn is_a_return(before: AppAttention, now: AppAttention) -> bool {
    before != AppAttention::Focused && now == AppAttention::Focused
}

/// Says who is looking at the application, for every surface without an attention of its own. The runner calls this as the platform reports it.
pub fn set_app_attention(now: AppAttention) {
    batch(|| {
        if is_a_return(attention().peek_thread(), now) {
            returns().set(returns().peek_thread() + 1);
        }
        attention().set(now);
    });
}

/// Takes the attention and the count of returns of another copy of this store, as the host of a guest reads them: a leaving and a return the host heard at once reach the guest as the return they are.
pub fn mirror_app_attention(now: AppAttention, returned: u64) {
    batch(|| {
        returns().set(returned);
        attention().set(now);
    });
}

/// Gives the active surface an attention of its own, or with `None` hands it back to the application's.
pub fn set_surface_app_attention(now: Option<AppAttention>) {
    batch(|| {
        let returned = now.map(|now| {
            let returned = is_a_return(attention().peek(), now);
            returns().peek() + u64::from(returned)
        });
        returns().set_surface(returned.as_ref());
        attention().set_surface(now.as_ref());
    });
}

/// Whether somebody is using the application, can see it or neither: [`AppAttention::Focused`] until the platform reports otherwise. Subscribes the caller.
pub fn use_app_attention() -> AppAttention {
    attention().get()
}

/// Non-reactive [`use_app_attention`], for event handlers and bridges.
pub fn peek_app_attention() -> AppAttention {
    attention().peek()
}

/// How many times the application went back to [`AppAttention::Focused`]. A page hidden and shown again hears of both at once, and an effect that reads [`use_app_attention`] alone sees nothing change: this counts it. Subscribes the caller.
pub fn use_app_returns() -> u64 {
    returns().get()
}

/// Non-reactive [`use_app_returns`].
pub fn peek_app_returns() -> u64 {
    returns().peek()
}

#[cfg(test)]
#[path = "attention.test.rs"]
mod tests;
