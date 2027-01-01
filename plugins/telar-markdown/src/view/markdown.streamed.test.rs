use std::sync::mpsc::channel;

use telar::{Emitter, Reactive, Task, spawn_stream};

use super::*;

/// A reply read in the background into the text a document draws.
struct Reading {
    shown: Shown,
    written: RwSignal<String>,
    arriving: RwSignal<bool>,
    readings: RwSignal<usize>,
    task: Task,
}

fn reading(client: impl FnOnce(Emitter<&'static str>) + Send + 'static) -> Reading {
    let (written, arriving) = (signal(String::new()), signal(true));
    let readings = signal(0);
    let props = MarkdownProps::props()
        .source(Reactive::of(move || {
            readings.update(|readings| *readings += 1);
            written.get()
        }))
        .streaming(arriving.read_only());
    let shown = Shown::new(props.build());
    let task = spawn_stream(
        client,
        move |piece| written.update(|written| written.push_str(piece)),
        move || arriving.set(false),
    );
    Reading {
        shown,
        written,
        arriving,
        readings,
        task,
    }
}

#[test]
fn the_pieces_that_come_between_two_frames_are_one_reading_of_the_text() {
    let (sent, all_sent) = channel();
    let reply = reading(move |out| {
        for _ in 0..1_000 {
            out.emit("word ");
        }
        sent.send(()).expect("the test waits for it");
    });
    let before = reply.readings.peek();
    all_sent.recv().expect("every piece is sent");
    telar::backend::drain_tasks();
    reply.shown.settle();
    assert_eq!(reply.written.peek().len(), 5_000);
    assert!(
        reply.readings.peek() - before <= 2,
        "the pieces, and the end"
    );
}

#[test]
fn a_reply_that_is_stopped_keeps_what_came_and_its_client_learns_of_it() {
    let (sent, first_sent) = channel();
    let (told, stopped) = channel();
    let reply = reading(move |out| {
        out.emit("Half a **re");
        sent.send(()).expect("the test waits for it");
        while !out.is_canceled() {
            std::thread::yield_now();
        }
        out.emit("ply**");
        told.send(()).expect("the test waits for it");
    });
    first_sent.recv().expect("the first piece is sent");
    telar::backend::drain_tasks();
    reply.task.cancel();
    reply.arriving.set(false);
    stopped.recv().expect("the client stops");
    telar::backend::drain_tasks();
    reply.shown.settle();
    assert_eq!(reply.written.peek(), "Half a **re");
    assert!(
        reply
            .shown
            .heard()
            .iter()
            .any(|node| node.name == "Half a **re")
    );
}
