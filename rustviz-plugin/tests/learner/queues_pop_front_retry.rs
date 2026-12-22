use std::collections::VecDeque;

fn main() {
    let mut jobs = VecDeque::from([String::from("ok"), String::from("bad")]);
    let mut failed = Vec::new();
    while let Some(job) = jobs.pop_front() {
        if job == "bad" {
            failed.push(job);
            continue;
        }
        println!("{job}");
    }
    println!("{}", failed.len());
}
