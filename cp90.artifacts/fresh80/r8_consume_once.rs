fn run_once<F>(task: F) -> usize
where
    F: FnOnce() -> usize,
{
    println!("Running the task");
    task()
}

fn main() {
    let pages = vec![String::from("intro"), String::from("body")];
    let title = String::from("Essay");

    let print_all = move || {
        let count = pages.len();
        for page in pages {
            println!("Printing {}", page);
        }
        count
    };

    let printed = run_once(print_all);
    println!("{}: {} pages", title, printed);
}
