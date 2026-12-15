struct Member {
    name: String,
}
fn main() {
    let mut v = vec![
        Member {
            name: String::from("first"),
        },
        Member {
            name: String::from("old"),
        },
    ];
    let r = &mut v;
    r.last_mut().unwrap().name = String::from("alias");
    assert_eq!(v[0].name, "first");
    assert_eq!(v[1].name, "alias");
}
