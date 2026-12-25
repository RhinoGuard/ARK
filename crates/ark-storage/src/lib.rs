//! Storage foundation for ARK.
//!
//! Currently implements the format-independent logical journal schema types
//! (`journal`) and fail-closed transaction/barrier state engine (`transaction`)
//! for `ST-13` / `ST-14` (`#84`).
//!
//! Wire framing/codec (`ST-03`), AEAD sealing (`ST-07`), nonce reservation (`ST-08`),
//! and concrete OS durable I/O backends (`ST-23`) remain decoupled behind trait
//! boundaries and are not yet implemented here.

#![forbid(unsafe_code)]

pub mod error;
pub mod journal;
pub mod transaction;
