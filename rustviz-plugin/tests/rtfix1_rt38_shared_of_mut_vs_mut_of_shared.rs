fn main() {
    let mut a = String::from("alpha");
    let b = String::from("beta");

    let r_mut = &mut a;
    let shared_of_mut: &&mut String = &r_mut;
    println!("{}", shared_of_mut);

    let mut r_shared = &a;
    let mut_of_shared: &mut &String = &mut r_shared;
    *mut_of_shared = &b;
    println!("{}", r_shared);
}
