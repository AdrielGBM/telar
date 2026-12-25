use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Count(u32);

impl Provided for Count {
    type Kind = AsService;
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Name(&'static str);

impl Provided for Name {
    type Kind = AsService;
}

struct Log(Vec<i32>);

impl Provided for Log {
    type Kind = AsService;
}

#[test]
fn scope_provide_inject() {
    Scope::with(|| {
        provide(Count(99)).unwrap();
        assert_eq!(use_service::<Count>(), Some(Count(99)));
    });
}

#[test]
fn scope_child_inherits_parent() {
    Scope::with(|| {
        provide(Name("from-parent")).unwrap();
        Scope::with(|| {
            assert_eq!(use_service::<Name>(), Some(Name("from-parent")));
        });
    });
}

#[test]
fn scope_child_shadows_parent() {
    Scope::with(|| {
        provide(Count(1)).unwrap();
        Scope::with(|| {
            provide(Count(2)).unwrap();
            assert_eq!(use_service::<Count>(), Some(Count(2)));
        });
    });
}

#[test]
fn scope_drop_restores_parent() {
    Scope::with(|| {
        provide(Name("parent")).unwrap();
        Scope::with(|| {
            provide(Name("child")).unwrap();
            assert_eq!(use_service::<Name>(), Some(Name("child")));
        });
        assert_eq!(use_service::<Name>(), Some(Name("parent")));
    });
}

#[test]
fn with_service_non_clone() {
    Scope::with(|| {
        provide(Log(vec![1, 2, 3])).unwrap();
        let len = with_service(|log: &Log| log.0.len());
        assert_eq!(len, Some(3));
    });
}

#[test]
fn try_inject_missing_returns_none() {
    Scope::with(|| {
        assert_eq!(use_service::<Count>(), None);
    });
}

#[test]
fn a_second_provide_on_one_owner_is_refused() {
    Scope::with(|| {
        provide(Count(1)).unwrap();
        assert_eq!(provide(Count(2)), Err(ServiceError::AlreadyRegistered));
        assert_eq!(use_service::<Count>(), Some(Count(1)));
    });
}

#[test]
fn scope_with_provides_service() {
    Scope::with(|| {
        provide(Count(42)).unwrap();
        assert_eq!(use_service::<Count>(), Some(Count(42)));
    });
    assert_eq!(use_service::<Count>(), None);
}

#[test]
fn scope_with_cleans_up_after_closure_returns() {
    Scope::with(|| {
        provide(Name("ephemeral")).unwrap();
        assert!(use_service::<Name>().is_some());
    });
    assert_eq!(
        use_service::<Name>(),
        None,
        "service must not be visible after Scope::with returns"
    );
}

#[test]
fn scope_with_nested() {
    Scope::with(|| {
        provide(Name("outer")).unwrap();
        Scope::with(|| {
            provide(Name("inner")).unwrap();
            assert_eq!(use_service::<Name>(), Some(Name("inner")));
        });
        assert_eq!(use_service::<Name>(), Some(Name("outer")));
    });
}
