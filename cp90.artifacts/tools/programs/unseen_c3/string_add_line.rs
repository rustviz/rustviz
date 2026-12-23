fn add_line(page: &mut String, line: &str) {
    page.push_str(line);
    page.push('\n');
}

fn main() {
    let mut page = String::with_capacity(100);
    let title = String::from("Shopping list");
    add_line(&mut page, &title);
    add_line(&mut page, "-------------");

    let items = ["eggs", "flour", "sugar"];
    for item in items {
        let line = format!("* {}", item);
        add_line(&mut page, &line);
    }

    print!("{}", page);
    println!("{} has {} lines", title, page.lines().count());
}
