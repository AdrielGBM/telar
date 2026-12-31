use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct WarningLog(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for WarningLog {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.0.lock().unwrap().push(message.0);
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Hears what the runtime warns of, in a process of the test's own: which log lines are on is cached once for the whole process, so one another test's thread reached first, with nobody listening there, would stay silent here.
pub(crate) struct Warnings(());

impl Warnings {
    /// What the runtime warns of while `taken_away` runs.
    pub(crate) fn during(&self, taken_away: impl FnOnce()) -> Vec<String> {
        let log = WarningLog::default();
        tracing::subscriber::with_default(log.clone(), taken_away);
        log.0.lock().unwrap().clone()
    }
}

/// Runs `body`, the test `test` of `module`, where it can hear every warning.
pub(crate) fn hearing_warnings(module: &str, test: &str, body: impl FnOnce(&Warnings)) {
    test_process::OwnProcess::new(module, test).run(|| body(&Warnings(())));
}
