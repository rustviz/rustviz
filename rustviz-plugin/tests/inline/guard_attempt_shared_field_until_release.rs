// combo: guard + rest_pat + partial_move: a guarded struct pattern with .. only partially moves the struct if the guard passes
struct Job {
    name: String,
    notes: String,
    priority: u8,
}

fn take_urgent(mut job: Job) -> (Option<String>, usize) {
    let taken = match job {
        Job { name, priority, .. } if { job.notes= Default::default(); priority > 5 } => Some(name),
        _ => None,
    };
    (taken, job.notes.len())
}

fn main() {
    let j = Job { name: String::from("a"), notes: String::from("b"), priority: 9 };
    let _ = take_urgent(j);
}
