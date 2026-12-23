fn example() {
    let mut x = 0;
    let r = &mut x;
    *r += 1;
    let u=String::new();
    let b=String::new();
    let mut y=&b;
    let w=&mut y;
    *w=&u;
    println!("{w}");
    println!("{y}");
}
