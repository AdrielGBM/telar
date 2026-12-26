use super::*;

/// Draws a frame that uses one buffer of each of `sizes` at once, and says how many of them it had to make.
fn draw(pool: &mut ScratchPool<usize, usize>, sizes: &[usize]) -> usize {
    let mut made = 0;
    let taken: Vec<_> = sizes
        .iter()
        .map(|size| {
            pool.take(size).unwrap_or_else(|| {
                made += 1;
                *size
            })
        })
        .collect();
    for buffer in taken {
        pool.give(buffer, buffer);
    }
    pool.end_frame();
    made
}

#[test]
fn a_frame_drawn_again_makes_nothing() {
    let mut pool = ScratchPool::new();
    assert_eq!(draw(&mut pool, &[8, 8, 3]), 3);
    for _ in 0..20 {
        assert_eq!(draw(&mut pool, &[8, 8, 3]), 0);
    }
    assert_eq!(pool.len(), 3);
}

#[test]
fn a_buffer_is_taken_only_by_its_own_size() {
    let mut pool = ScratchPool::new();
    pool.give(8, "eight");
    assert_eq!(pool.take(&3), None);
    assert_eq!(pool.take(&8), Some("eight"));
    assert_eq!(pool.take(&8), None);
}

#[test]
fn a_size_that_changes_on_every_frame_leaves_a_bounded_few_behind() {
    let mut pool = ScratchPool::new();
    let mut most = 0;
    for size in 0..200 {
        draw(&mut pool, &[size]);
        most = most.max(pool.len());
    }
    assert!(most <= SCRATCH_FRAMES as usize, "{most} held at once");
}

#[test]
fn frames_that_take_turns_keep_the_buffers_of_each_other() {
    let mut pool = ScratchPool::new();
    draw(&mut pool, &[8]);
    draw(&mut pool, &[3]);
    for _ in 0..20 {
        assert_eq!(draw(&mut pool, &[8]), 0);
        assert_eq!(draw(&mut pool, &[3]), 0);
    }
}

#[test]
fn what_a_deeper_frame_needed_goes_while_shallower_ones_are_drawn() {
    let mut pool = ScratchPool::new();
    draw(&mut pool, &[8, 8, 8, 8, 8]);
    for _ in 0..=SCRATCH_FRAMES {
        draw(&mut pool, &[8, 8]);
    }
    assert_eq!(pool.len(), 2);
}

#[test]
fn a_buffer_recorded_work_still_reads_is_free_in_the_next_frame() {
    let mut pool = ScratchPool::new();
    pool.give_after_frame(8, "recorded");
    pool.end_frame();
    assert_eq!(pool.take(&8), None);
    pool.begin_frame();
    assert_eq!(pool.take(&8), Some("recorded"));
}
