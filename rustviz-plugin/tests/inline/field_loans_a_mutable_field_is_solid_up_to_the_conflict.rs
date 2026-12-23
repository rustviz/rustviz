struct Job {
    name: String,
    left: u32,
}

fn main() {
    let mut jobs = vec![Job { name: String::from("a"), left: 0 }];
    let view = &mut jobs[0];
    if view.left == 0 {
        println!("{}", view.name);
        jobs.pop();
    }
    println!("{}", jobs.len());
}
