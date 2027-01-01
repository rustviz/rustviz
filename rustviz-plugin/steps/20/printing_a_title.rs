#![allow(unused)]

fn printing_a_title(mut title: String, add: bool) {
    let first = &title;
    if add {
        title += "!";
    } else {
        println!("{first}");
    }
    let titles = vec![title];
}

fn choosing_titles(first: String, second: String, together: bool) {
    let titles = if together {
        vec![first + &second]
    } else {
        vec![first, second]
    };
    println!("{titles:?}");
}
