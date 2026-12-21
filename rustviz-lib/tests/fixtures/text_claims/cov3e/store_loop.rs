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
    for _ in 0..2 {
        v.last_mut().unwrap().name = String::from("new");
    }
    assert_eq!(v[0].name, "first");
    assert_eq!(v[1].name, "new");
}
