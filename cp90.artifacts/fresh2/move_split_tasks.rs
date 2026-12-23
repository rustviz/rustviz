#[derive(Debug)]
struct Task {
    title: String,
    priority: u8,
}

impl Task {
    fn is_urgent(&self) -> bool {
        self.priority > 5
    }
}

fn main() {
    let tasks = vec![
        Task { title: String::from("pay rent"), priority: 9 },
        Task { title: String::from("water plants"), priority: 3 },
        Task { title: String::from("call dentist"), priority: 6 },
    ];
    let mut today = Vec::new();
    let mut later = Vec::new();

    for task in tasks {
        if task.is_urgent() {
            today.push(task);
        } else {
            println!("{} can wait", task.title);
            later.push(task);
        }
    }

    println!("Today: {:?}", today);
    println!("Later: {:?}", later);
}
