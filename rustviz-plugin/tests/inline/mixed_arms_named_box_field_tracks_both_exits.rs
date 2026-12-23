struct Job { task: Option<Box<i32>>, owner: String }
fn run(mut job: Job, outer: bool) {
    if outer {
        if let Some(t) = job.task { drop(t); }
    }
    job.owner.push('!');
}
