fn f(c:bool){
    let (mut x,mut y)=(0,0);
    let mut r=&mut x;
    if c { r=&mut y; }
    *r=9;
    println!("{x} {y}");
}
