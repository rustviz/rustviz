struct Job { name: String, notes: String, priority: u8 }
fn f(job: Job) -> (Option<String>, usize) {
    let taken = match job {
        Job { name, priority, .. } if priority > 5 => Some(name),
        _ => None,
    };
    (taken, job.notes.len())
}
