fn ends(b: Box<Box<Box<[String;3]>>>) -> (String,String) {
    let [x, _, z] = ***b;
    (x,z)
}
