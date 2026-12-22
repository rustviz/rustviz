// Fixed error[E0502]: cannot borrow `tasks` as mutable because it is also borrowed as immutable
fn main() {
    let mut tasks = vec![String::from("cook"), String::from("call Bo"), String::from("clean")];
    let mut extra = Vec::new();
    for task in &tasks {
        if let Some(name) = task.strip_prefix("call ") {
            extra.push(format!("write to {name}"));
        }
    }
    tasks.extend(extra);
    println!("{tasks:?}");
}
