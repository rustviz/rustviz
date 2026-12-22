struct Job {
    name: String,
    left: u32,
}

fn main() {
    let mut jobs = vec![Job { name: String::from("a"), left: 0 }];
    if let Some(job) = jobs.last_mut() {
        if job.left == 0 {
            println!("{}", job.name);
            jobs.pop();
        }
    }
    println!("{}", jobs.len());
}
