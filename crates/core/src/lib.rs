//! Everything in Windows Flow that can be reasoned about without Windows.
//! This crate has no dependencies and no `unsafe`; its tests run on any system.
#![forbid(unsafe_code)]

pub mod cal;
pub mod calc;
pub mod config;
pub mod dock;
pub mod genie;
pub mod motion;
pub mod release;
pub mod search;
pub mod spread;
pub mod tiles;
pub mod timer;
