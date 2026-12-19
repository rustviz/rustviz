struct Job { name: String, tags: Vec<String> }
fn run(job: Job, quiet: bool) -> usize {
    let Job { name, tags } = job;
    let n = if quiet {
        tags.len()
    } else {
        for t in &tags {
            println!("{}", t);
        }
        drop(name);
        0
    };
    n + tags.len()
}
fn main() { run(Job { name: String::new(), tags: vec![] }, true); }
