// shape: patterns: a guarded arm that moves a tuple field, then a fallback arm.
// Found by ver13 (probes/shapes/s41_guard_moves_then_fallback.rs); class CR18.
fn keep(v: Vec<i32>) -> usize {
    v.len()
}

fn main() {
    let data = (vec![1, 2, 3], true);
    let n = match data {
        (v, true) if !v.is_empty() => keep(v),
        (v, _) => v.len() + 100,
    };
    println!("{n}");
}
