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
    v.get_mut(1).unwrap().name = String::from("new");
    assert_eq!(v[0].name, "first");
    assert_eq!(v[1].name, "new");
}
