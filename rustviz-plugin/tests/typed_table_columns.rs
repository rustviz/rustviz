// Both bindings are called `value`, but rustc assigns different locals.
// Each tuple also has independently movable fields with the same spelling.
pub fn sibling_columns() {
    {
        let value = (String::from("first"), String::from("retained"));
        drop(value.0);
        println!("{}", value.1);
    }
    {
        let value = (String::from("second"), String::from("retained"));
        drop(value.1);
        println!("{}", value.0);
    }
}
