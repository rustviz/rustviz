use std::sync::atomic::Ordering::*;

#[deny(unreachable_patterns)]
fn away(order: std::sync::atomic::Ordering) {
    match order {
        Relaxed => (),
        Release => (),
        Acquire => (),
        AcqRel => (),
        SeqCst => (),
        _ => (),
    }
}

#[non_exhaustive]
enum Side { Left, Right }

fn here(side: Side) {
    match side {
        Side::Left => (),
        Side::Right => (),
        _ => (),
    }
}

fn twice(order: std::sync::atomic::Ordering) {
    match order {
        Relaxed => (),
        std::sync::atomic::Ordering::Relaxed => (),
        _ => (),
    }
}

fn closed(order: std::cmp::Ordering) {
    use std::cmp::Ordering::*;
    match order {
        Less => (),
        Equal => (),
        Greater => (),
        _ => (),
    }
}

fn either(side: Side) {
    match side {
        Side::Left => (),
        Side::Right => (),
    }
}
