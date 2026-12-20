//! Storage foundation for ARK.
//!
//! This crate currently contains only format-independent checked-arithmetic groundwork. It does
//! not yet implement persistence, storage formats, encryption, authentication, journaling,
//! recovery, filesystem mediation, or durability guarantees.
//!
//! Persistent capabilities must be introduced only after their respective architecture,
//! cryptographic, and platform-I/O contracts have been reviewed and accepted.

#![forbid(unsafe_code)]

mod bounds;
