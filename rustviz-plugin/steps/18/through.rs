#![allow(unused)]

fn replace(mut x: String, y: String) -> String {
    let r = &mut x;
    *r = y;
    r.push('!');
    x
}

fn outside(r: &mut String, y: String) {
    *r = y;
    r.push_str("!");
}

fn twice(mut x: String, y: String) {
    let r = &mut x;
    let q = &mut *r;
    *q = y;
    *r = String::new();
}

fn same_name(mut x: String, y: String) -> String {
    let r = &mut x;
    {
        let x = y;
        *r = x;
    }
    x
}

struct Ticket(u8);

fn ticket(r: &mut Ticket, next: Ticket) {
    *r = next;
}
