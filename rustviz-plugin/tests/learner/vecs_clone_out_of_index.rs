// Fixed error[E0507]: cannot move out of index of `Vec<String>`
fn pick(names: &Vec<String>, wanted: usize) -> String {
    if wanted >= names.len() {
        return String::from("nobody");
    }
    let mut name = names[wanted].clone();
    name.push('*');
    name
}

fn main() {
    let names = vec![String::from("Ana"), String::from("Bo")];
    let captain = pick(&names, 1);
    let keeper = pick(&names, 7);
    println!("{captain}, {keeper} of {names:?}");
}
