struct Group {
    leader: String,
    rest: Vec<String>,
}
impl From<Vec<String>> for Group {
    fn from(mut names: Vec<String>) -> Self {
        let leader = match names.pop() {
            Some(name) => name,
            None => String::from("nobody"),
        };
        Group { leader, rest: names }
    }
}
impl From<Group> for Vec<String> {
    fn from(group: Group) -> Vec<String> {
        let mut all = group.rest;
        all.push(group.leader);
        all
    }
}
fn main() {
    let names = vec![String::from("bo"), String::from("ana")];
    let group: Group = names.into();
    println!("{} leads {}", group.leader, group.rest.len());
    let back = Vec::from(group);
    println!("{back:?}");
}
