// The text of a dropped temporary, quotes included, in a caption's attributes.
enum Tag { Named(String), Empty }

fn main() {
    match Tag::Named("a<b".to_string()) {
        Tag::Empty => println!("empty"),
        Tag::Named(ref name) if "x" != &**name => println!("other"),
        Tag::Named(ref name) if "a<b" == &**name => (),
        _ => println!("no"),
    }
}
