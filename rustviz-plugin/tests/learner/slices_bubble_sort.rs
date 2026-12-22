fn sort(names: &mut [String]) -> u32 {
    let mut rounds = 0;
    loop {
        let mut swapped = false;
        for i in 1..names.len() {
            if names[i - 1] > names[i] {
                names.swap(i - 1, i);
                swapped = true;
            }
        }
        if !swapped {
            return rounds;
        }
        rounds += 1;
    }
}

fn main() {
    let mut names = vec![String::from("Cy"), String::from("Al"), String::from("Bo")];
    let rounds = sort(&mut names);
    println!("{names:?} in {rounds} rounds");
}
