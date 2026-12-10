#![no_std]
//! Voir Cargo.toml : même macro `link!` que windows-link, sans « raw-dylib ».
pub use windows_targets::link;
