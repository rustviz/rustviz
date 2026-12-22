use std::thread;

fn main() {
    let tickets = vec![14, 77, 20];
    let lucky = 77;
    let mut winner = None;
    thread::scope(|s| {
        s.spawn(|| {
            for (index, ticket) in tickets.iter().enumerate() {
                if *ticket == lucky {
                    winner = Some(index);
                    break;
                }
            }
        });
    });
    match winner {
        Some(index) => println!("ticket {index} wins"),
        None => println!("no winner in {tickets:?}"),
    }
}
