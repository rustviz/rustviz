fn main() {
    let mut s = String::from("a");
    let mut n = 0;
    let mut keep: &mut str = &mut String::new();
    while n < 2 {
        n += 1;
        if n == 2 { keep = s.as_mut_str(); break; }
        println!("loop");
    }
    println!("after");
    println!("after2");
    keep.make_ascii_uppercase();
    println!("{}", s);
}
