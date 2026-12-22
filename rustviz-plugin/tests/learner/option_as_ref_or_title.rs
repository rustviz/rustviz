// Fixed error[E0507]: cannot move out of `self.note` which is behind a shared reference
struct Task {
    title: String,
    note: Option<String>,
}

impl Task {
    fn label(&self) -> &String {
        self.note.as_ref().unwrap_or(&self.title)
    }
}

fn main() {
    let mut task = Task { title: String::from("wash"), note: None };
    println!("{}", task.label());
    task.note = Some(String::from("by hand"));
    let label = task.label();
    if label.len() > 4 {
        println!("{label}");
    }
}
