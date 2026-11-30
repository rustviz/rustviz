fn len_of(s: &String) -> usize {
    s.len()
}

fn mut_gen<T>(_t: &mut T) {}

fn first<'a>(s: &'a String) -> &'a str {
    s.as_str()
}

fn split(s: String) -> (String, i32) {
    (s, 1)
}

fn main() {
    let mut s = String::from("hey");
    let mut s2 = String::from("hi");
    let mut b = Box::new(s2);
    let s = &s;
    let mut n = 0;
    while n < 3 {
        n += 1;
        if b.len() > 2 {
            break;
        }
        let r = s;
        let mut s3 = if r.is_empty() {
            String::from("abc")
        } else {
            String::from("abc")
        };
    }
    let mut r2 = s;
    let m = b.as_mut();
    (s2, n) = split(String::from("rust"));
    if s.is_empty() {
        let r3 = &s2;
        let x2 = first(&s2);
    } else if m.len() > 2 {
        println!("{}", s);
        let mut o: Option<String> = None;
        len_of(&s2);
    } else {
        if m.len() > 2 {
            mut_gen(m);
            let m2 = b.as_mut();
        } else if r2.is_empty() {
            let m3 = b.as_mut();
        } else {
            println!("{} {}", n, r2);
        }
    }
}
