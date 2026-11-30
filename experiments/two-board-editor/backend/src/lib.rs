#![no_std]

#[cfg(any(
    all(feature = "chip-a", feature = "chip-b"),
    not(any(feature = "chip-a", feature = "chip-b"))
))]
compile_error!("select exactly one chip feature");

include!(concat!(env!("OUT_DIR"), "/chip.rs"));

pub const SELECTED_CHIP: &str = GENERATED_ID;
