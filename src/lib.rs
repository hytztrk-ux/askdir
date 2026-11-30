//! askdir: ask questions about a folder of documents, on your own machine.
//!
//! The binary is a thin layer over these modules; they are public so the
//! integration tests can use them directly.

pub mod ask;
pub mod chunk;
pub mod config;
pub mod extract;
pub mod i18n;
pub mod indexer;
pub mod llm;
pub mod normalize;
pub mod search;
pub mod store;
pub mod walk;
