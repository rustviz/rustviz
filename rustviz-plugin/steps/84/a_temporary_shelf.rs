#![allow(unused)]

fn for_one_visitor(ready: bool) {
    let mut books = vec!["Emma"];
    let added = ready && {
        let title = String::from("Heidi");
        books.push(title.as_str());
        true
    };
    println!("{added}");
}

fn more_books(ready: bool, late: bool) {
    let mut books = Vec::new();
    if ready {
        let title = String::from("Emma");
        if late {
            books.push(&title);
        } else {
            println!("{books:?}");
        }
    }
}

fn same_name(ready: bool) {
    let title = String::from("Emma");
    let mut books = vec![&title];
    if ready {
        let title = String::from("Heidi");
        books.push(&title);
    }
    println!("{title}");
}
