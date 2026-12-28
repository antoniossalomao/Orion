//! Ferramentas nativas, todas sob a política de risco.

pub mod apps;
pub mod audio;
pub mod system_extra;
pub mod builtin;
pub mod calc;
pub mod camera;
pub mod desktop;
pub mod files_extra;
pub mod documents;
pub mod fs_tools;
pub mod media;
pub mod navegador;
pub mod navegador_proxy;
pub mod ooxml;
pub mod spotify;
pub mod ops_tools;
pub mod processes;
pub mod system_tools;
pub mod pptx;
pub mod vision;
pub mod vault_reorg;
pub mod media_extra;
pub mod web;
pub mod registry;

pub use registry::{Args, Tool, ToolError, ToolRegistry};
