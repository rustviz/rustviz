fn main() {
    let mut names = vec![String::from("Iris"), String::from("Noah")];

    let first_length = {
        let first = &names[0];
        first.len()
    };

    {
        let names = &mut names;
        names.push(String::from("Emil"));
    }

    let count = names.len();
    println!("{} names, the first has {} letters", count, first_length);
    let names = names.join(" and ");
    println!("{}", names);
}
