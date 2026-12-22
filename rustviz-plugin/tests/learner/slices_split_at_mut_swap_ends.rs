fn swap_ends(names: &mut [String]) -> bool {
    if names.len() < 2 {
        return false;
    }
    let middle = names.len() / 2;
    let (front, back) = names.split_at_mut(middle);
    if let Some(last) = back.last_mut() {
        std::mem::swap(&mut front[0], last);
    }
    true
}

fn main() {
    let mut names = vec![String::from("a"), String::from("b"), String::from("c")];
    let changed = swap_ends(&mut names);
    println!("{changed} {names:?}");
}
