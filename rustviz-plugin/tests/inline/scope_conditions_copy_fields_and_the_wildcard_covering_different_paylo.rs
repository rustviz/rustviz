enum Job { Rest, Tick(u32), Run(String) }
fn fallback(t: Job) {
    match t {
        Job::Tick(n) => { let _ = n; },
        _ => return,
    }
}
