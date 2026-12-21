// shape: closures: an FnMut closure passed to a generic fn.
// Found by ver13b (probes/fresh/f17_fnmut_counter.rs).
fn apply<F: FnMut() -> u32>(mut f: F, times: u32) -> u32 {
    let mut last = 0;
    for _ in 0..times {
        last = f();
    }
    last
}
fn main() {
    let mut hits = 0;
    let mut log = String::new();
    let result = apply(|| {
        hits += 1;
        log.push('x');
        hits
    }, 3);
    println!("{result} {hits} {log}");
}
