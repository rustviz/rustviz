use crate::svg_generator::data::{ResourceAccessPoint, State};

pub enum LineStyle {
  OwnerLine,
  RefValueLine,
  RefDataLine,
}

pub enum OwnerLine {
  // what is the owner's current status?
  Solid,     // you can assign to, write and read from this owner
  Hollow,    // you can only read the data from this RAP.
  Dotted,    // you cannot read nor write the data from this RAP temporarily (borrowed away by a mut reference)
  Empty,     // you cannot read nor write the data from this RAP forever (moved)
}

pub(crate) fn determine_owner_line_styles(
    rap: &ResourceAccessPoint,
    state: &State
) -> OwnerLine {
    // Hollow tracks "read-only" — either because the binding is
    // immutable (`let x`, can't write) or because an immutable
    // borrow is currently alive on the owner (PartialPrivilege).
    // Solid is reserved for the mutable-binding-no-borrow case
    // where the owner can both read and write right now. The loan
    // itself is communicated by the borrow-region trapezoid drawn
    // on the borrower's column, not by varying the lender's
    // stroke style.
    let state = match state {
        State::ManuallyTaken { wrapper } => wrapper.as_ref(),
        state => state,
    };
    match (state, rap.is_mut()) {
        (State::FullPrivilege{..}, true) => OwnerLine::Solid,
        (State::FullPrivilege{..}, false) => OwnerLine::Hollow,
        (State::PartialPrivilege{..}, _) => OwnerLine::Hollow,
        // Mutably lent out (#722): a faint dotted line, so the events
        // during and at the end of the lend sit on the column.
        (State::RevokedPrivilege{..}, _) => OwnerLine::Dotted,
        _ => OwnerLine::Empty,
    }
}


// Will show up as colorful or grayed out
pub enum RefValueLine {
  // can you reassign the ref (self) to something else right after this line? Depend on & or &mut 
  // (i.e. static object will never be re-assignable. For mutable objects, it depends)
  // if there is a current borrowing on a mutable object, then it is not reassignable
  
  // This will show up as a colorful line
  Reassignable,           // this ref is declared as 
                          // mut ref = &x;
                          // or 
                          // mut ref = &mut x;
                          // and currently no second-level reference is borrowing from it. So you can in fact reassign it. 
  // This will be a grayed out line
  NotReassignable,        // anything else.
}

// NOTE that the style coincide with OwnerLine, but we use the data structure to distinguish the semantics internally 
pub enum RefDataLine {
  // can you change the data this reference points to? I.e. you might need to dereference multiple times
  Solid,     // we can r/w data
  Hollow,    // can only read data
  Dotted,    // cannot read or write, because self is borrowed by yet another &mut
  Empty,     // you cannot read nor write the data from this RAP forever (after last use)
}
