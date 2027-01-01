#![allow(unused)]

fn value(name: String) -> String {
    return (
        (name
        )
    );
}

fn leaving(name: String) -> String {
    (
        (return (name
        )
        )
    );
}

struct Ticket {
    name: String,
    price: i32,
}

fn pack(mut ticket: Option<Ticket>, name: String, price: i32) {
    let old = &ticket;
    ticket = (
        Some(
            (Ticket {
                name: (name
                ),
                price: (price + 1
                ),
            }
            )
        )
    );
    let sold = ticket;
}

fn message(mut title: String) {
    let text = (
        format!("[{title}]")
    );
    let names: Vec<String> = (
        vec![]
    );
}
