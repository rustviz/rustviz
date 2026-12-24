// Two closing brackets followed by the end of a generic argument
// must survive XML as the type Box<[[u8; 1]]>. "b owns a Box."
fn main() {
    let b: Box<[[u8; 1]]> = Box::new([[5u8]]);
    assert_eq!(b, Box::new([[5u8]]) as Box<[[u8; 1]]>);
}
