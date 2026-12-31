//! The game as it's played: the capture, and what is read from it.

pub mod gamestate;
mod handoff;
pub mod live_match;
pub mod service;
pub mod shop;
pub mod shop_worker;
mod turnover;

pub use handoff::Run;
