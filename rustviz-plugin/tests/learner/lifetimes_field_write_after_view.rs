struct Job {
    name: String,
    left: u32,
}

fn main() {
    let mut job = Job { name: String::from("a"), left: 0 };
    let view = &mut job;
    if view.left == 0 {
        println!("{}", view.name);
        job.left = 5;
    }
    println!("{} {}", job.left, job.name);
}
