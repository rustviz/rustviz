pub fn f(s: String) {
    drop(s);
    let _ = s;
    #[cfg(borrow)]
    let _r = &s;
}

// Accepted. bb1[2] is PlaceMention(_1). --cfg borrow gives E0382 at &s
// on L5 citing the move on L2.
