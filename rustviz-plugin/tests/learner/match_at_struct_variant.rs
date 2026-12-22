#[derive(Debug)]
enum Job {
    Build(String),
    Test { name: String, slow: bool },
}
fn run(job: Job) -> String {
    match job {
        slow @ Job::Test { slow: true, .. } => {
            println!("skipping {:?}", slow);
            String::from("skipped")
        }
        Job::Test { name, .. } => name,
        Job::Build(target) => target + " built",
    }
}
fn main() {
    let job = Job::Test { name: String::from("unit"), slow: false };
    println!("{}", run(job));
    println!("{}", run(Job::Build(String::from("app"))));
}
