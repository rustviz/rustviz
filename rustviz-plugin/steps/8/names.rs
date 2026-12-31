#![allow(unused)]

fn entered(mut x: String, y: String, z: String) -> String {
    let missing: String;
    {
        let x = y;
        let y = z;
        let missing = 1;
        let x = String::from("last");
    }
    missing = x;
    missing
}

fn written(x: String) -> String {
    let x = {
        let x = x;
        x
    };
    {
        let x = true;
    }
    x
}

fn restored(mut r#type: String) -> String {
    r#type;
    {
        let r#type = 's';
    }
    r#type = String::from("back");
    r#type
}
