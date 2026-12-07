//! Every caller that opens the process-wide GPU at once gets the one device, and a later caller gets it without opening another.

use telar_renderer_hardware::{gpu, testing::skip_without_gpu};

const OPENERS: usize = 8;

#[test]
fn concurrent_openers_share_one_device() {
    let barrier = std::sync::Barrier::new(OPENERS);
    let opened: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..OPENERS)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    gpu::open()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("an opener panicked"))
            .collect()
    });

    let mut devices = Vec::new();
    for result in opened {
        match result {
            Ok(shared) => devices.push(shared.device),
            Err(e) => {
                skip_without_gpu("shared GPU opening test", e);
                return;
            }
        }
    }

    assert_eq!(devices.len(), OPENERS);
    assert!(devices.windows(2).all(|pair| pair[0] == pair[1]));

    let later = gpu::open().expect("a GPU that opened once opens again");
    assert!(later.device == devices[0]);
    let peeked = gpu::shared().expect("an opened GPU is readable without opening");
    assert!(peeked.device == devices[0]);
}
