use std::sync::Mutex;

fn main() {
    let jobs = Mutex::new(vec![String::from("sweep"), String::from("mop")]);
    jobs.lock().unwrap().push(String::from("dust"));
    let next = jobs.lock().unwrap().pop();
    match next {
        Some(job) => println!("do {}", job),
        None => println!("rest"),
    }
    let left = jobs.lock().unwrap().len();
    println!("{} left", left);
}
