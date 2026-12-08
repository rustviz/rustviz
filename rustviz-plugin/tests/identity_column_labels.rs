// These sibling bindings have the same written name and different MIR
// locals. Their different types need separate drawn columns.
fn main() {
    {
        let value = String::from("first");
        assert_eq!(value, "first");
    }
    {
        let value = 7_u32;
        assert_eq!(value, 7);
    }
}
