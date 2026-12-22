// Fixed error[E0506]: cannot assign to `stop.next` because it is borrowed
struct Stop {
    name: String,
    next: Option<Box<Stop>>,
}

fn extend(first: &mut Stop, name: &str) -> usize {
    let mut length = 1;
    let mut stop = first;
    while stop.next.is_some() {
        stop = stop.next.as_mut().unwrap();
        length += 1;
    }
    stop.next = Some(Box::new(Stop { name: name.to_string(), next: None }));
    length + 1
}

fn main() {
    let mut line = Stop { name: String::from("Harbour"), next: None };
    extend(&mut line, "Market");
    let length = extend(&mut line, "Museum");
    println!("{length} stops from {}", line.name);
    if let Some(second) = &line.next {
        println!("then {}", second.name);
    }
}
