fn add(list: &mut Vec<String>, item: String) {
    list.push(item);
}

fn shopping(urgent: bool, item: String) {
    let mut list = Vec::new();
    if urgent {
        add(&mut list, item);
    } else {
        println!("{item}");
    }
    let length = list.len();
    println!("{length}");
}

fn entry(active: bool, mut list: Vec<String>) {
    let r = &list;
    if active {
        list.push(format!("{r:?}"));
    } else {
        list.push(String::from("-"));
    }
    println!("{list:?}");
}

fn counter(debug: bool, display: &mut String) {
    if debug {
        eprintln!("{display}");
    }
    display.push_str("!");
}
