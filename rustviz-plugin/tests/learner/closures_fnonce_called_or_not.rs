fn run_once<F: FnOnce() -> String>(task: F, enabled: bool) -> String {
    if enabled {
        task()
    } else {
        String::from("off")
    }
}

fn main() {
    let message = String::from("on");
    let task = move || message;
    let status = run_once(task, true);
    println!("{status}");
    let count = 3;
    let report = run_once(|| format!("{count} runs, {status}"), count > 2);
    println!("{report}");
}
