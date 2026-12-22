use std::collections::VecDeque;

struct Job {
    name: String,
    left: u32,
}

fn main() {
    let mut jobs = VecDeque::new();
    jobs.push_back(Job { name: String::from("print"), left: 2 });
    while let Some(job) = jobs.front_mut() {
        job.left -= 1;
        if job.left == 0 {
            println!("{} done", job.name);
            jobs.pop_front();
        }
    }
    println!("{}", jobs.len());
}
