fn run(x: String, y: String, left: bool, choose: bool, gate: bool) {
    let v = loop {
        if choose {break if left {x} else {y};}
        if gate {return;}
        break x;
    };
    drop(v);
}
