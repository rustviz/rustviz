#![allow(unused)]

fn send(x: String, keep: String) -> String {
    let y = {
        let b = keep;
        {
            let c = String::from("c");
            x
        }
    };
    return {
        let d = String::from("d");
        y
    };
}

fn units(mut a: ()) {
    let b = {
        {
            let c = a;
            c
        }
    };
    let d = {
        a = ()
    };
    let e = {};
    let i = {
        5
    };
}

fn not_a_store(mut y: String, a: String) {
    y = ({ a });
}

fn not_an_exit(x: String) -> String {
    { return x; }
}
