use std::cmp::Reverse;

fn sort_rest(line: &mut [String]) {
    let Some((leader, rest)) = line.split_first_mut() else {
        return;
    };
    rest.sort_by_key(|name| Reverse(name.len()));
    if let Some(next) = rest.first() {
        leader.push_str(" before ");
        leader.push_str(next);
    }
}

fn main() {
    let mut line = vec![String::from("Lou"), String::from("Al"), String::from("Maria")];
    sort_rest(&mut line);
    println!("{line:?}");
    sort_rest(&mut line[2..]);
    let last = line.pop();
    println!("{last:?} {}", line[0]);
}
