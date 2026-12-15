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
    let edit = |v: &mut Vec<Member>| {
        v.last_mut().unwrap().name = String::from("edit");
    };
    edit(&mut v);
    assert_eq!(v[0].name, "first");
    assert_eq!(v[1].name, "edit");
}
