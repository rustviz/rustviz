//! What is left of the text stage before `account`: its switch, which still
//! names the default reading of a body in many places. (`replay.rs` is read
//! by the installed-plugin tests alone.)

/// `RV3_TOOLTIP_V2=0` is the only opt-out, for the tests written for the
/// first wording.
pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_TOOLTIP_V2").is_none_or(|v| v != "0")
}
