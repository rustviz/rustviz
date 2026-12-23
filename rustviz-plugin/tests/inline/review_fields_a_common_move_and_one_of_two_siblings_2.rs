struct T { x: String, y: String, z: String }
fn f(mut t: T, c: bool) {
    let u = if c {
        T { x: String::new(), ..t }
    } else {
        T { y: String::new(), ..t }
    };
    let b = u.z;
}
