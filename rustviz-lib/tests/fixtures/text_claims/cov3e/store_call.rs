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
    fn make() -> String {
        String::from("call")
    }
    v.last_mut().unwrap().name = make();
    assert_eq!(v[0].name, "first");
    assert_eq!(v[1].name, "call");
}
