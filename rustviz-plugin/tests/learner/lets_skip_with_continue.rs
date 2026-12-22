// Fixed error[E0381]: used binding `task` is possibly-uninitialized
fn main() {
    let days = [("mon", 4), ("tue", 0), ("wed", 9)];
    let mut plan = Vec::new();
    for (day, hours) in days {
        let task;
        if hours > 8 {
            task = String::from("rest");
        } else if hours > 0 {
            task = format!("work {hours}h");
        } else {
            println!("{day} is free");
            continue;
        }
        plan.push((day, task));
    }
    println!("{plan:?}");
}
