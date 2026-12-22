use std::sync::Mutex;

fn main() {
    let tickets = Mutex::new(vec![4, 7, 9]);
    let mut sold = 0;
    while let Some(ticket) = tickets.lock().unwrap().pop() {
        if ticket == 7 {
            continue;
        }
        println!("ticket {ticket}");
        sold += 1;
    }
    println!("{sold}");
}
