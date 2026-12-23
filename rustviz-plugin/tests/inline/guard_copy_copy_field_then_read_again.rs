struct Job {
    name: String,
    notes: String,
    priority: u8,
}

fn take_urgent(job: Job) -> (Option<String>, usize) {
    let taken = match job {
        Job { name, priority, .. } if priority > 5 => { let _=(&job.notes, job.priority); Some(name) },
        _ => None,
    };
    (taken, job.notes.len())
}
