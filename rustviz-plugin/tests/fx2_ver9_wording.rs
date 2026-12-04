// fx2 (ver9's wording items): the names a tooltip uses for what the student
// wrote. Each function is one construct.
//
// 3. An enum payload has no place expression (`w.0` on an Option is E0609):
//    the destination of a constructor is "the Some payload of w".
// 10. A `?` is the `?` operator, never `branch`; a `for` loop is the `for`
//    loop, never `into_iter`; a method call on a receiver is named whole
//    (`s1.clone`), never by the bare method.
// D19. A comparison the student wrote as `a == b` is that expression, never `eq`.
// D23. A reference an implicit dereference makes and a field keeps is borrowed
//    by that field.
// 13. A literal is shown as written (`1`, not `1_i32`); a long expression in a
//    note is never cut inside a string literal; a part of a returned array is
//    part of the return value.
struct Excerpt<'a> {
    part: &'a str,
}

pub fn payload_in_constructor(c: bool) {
    let d = String::from("d");
    let e = String::from("e");
    let w;
    w = Some(if c { d } else { e });
    println!("{:?}", w);
}

pub fn question_mark(a: &str) -> Result<i32, std::num::ParseIntError> {
    let n = a.parse::<i32>()?;
    Ok(n)
}

pub fn clone_arrow() {
    let s1 = String::from("hello");
    let s2 = s1.clone();
    println!("{s1} {s2}");
}

pub fn for_loop(v: Vec<String>) {
    for s in v {
        println!("{s}");
    }
}

pub fn comparison(a: &String, b: &String) -> bool {
    a == b
}

pub fn keeper() {
    let s = String::from("text");
    let e = Excerpt { part: &s };
    println!("{}", e.part);
}

pub fn literal_as_written() {
    let v = vec![1, 2, 3];
    println!("{}", v[0]);
}

pub fn utf8() {
    String::from_utf8_lossy(b"hi");
    ::std::string::String::from_utf8_lossy(b"ho");
}

pub fn returned_array() -> [String; 2] {
    [String::from("a"), String::from("b")]
}

pub fn for_destructure(pairs: Vec<(String, i32)>) {
    for (name, n) in pairs {
        println!("{name} {n}");
    }
}

fn main() {
    payload_in_constructor(true);
    let _ = question_mark("5");
    clone_arrow();
    for_loop(vec![String::from("x")]);
    let _ = comparison(&String::from("a"), &String::from("b"));
    keeper();
    literal_as_written();
    utf8();
    let _ = returned_array();
    for_destructure(vec![(String::from("n"), 1)]);
}
