//! Published checksum algorithms used by African identifiers and payment cards.
//!
//! Only a handful of the identifiers Sheeled targets carry a reliable published
//! checksum. These are the ones it can be sure about:
//!
//! - ISO/IEC 7812 **Luhn** — payment cards, and South African ID numbers.
//! - Central Bank of Nigeria **NUBAN** weighted mod-10 — Nigerian bank accounts.
//! - Generic **weighted mod-11** — a building block for schemes whose exact
//!   overflow convention is configurable.

pub mod luhn;
pub mod nuban;
pub mod weighted;

pub use luhn::{luhn_check_digit, luhn_valid};
pub use nuban::{nuban_check_digit, nuban_valid};
pub use weighted::{weighted_mod11, Mod11Map};
