pub mod bootstrap;
pub mod descriptions;
pub mod disable;
pub mod links;
pub mod mcp;
pub mod paths;
pub mod rules;
pub mod status;
pub mod tui;

pub type Result<T> = color_eyre::eyre::Result<T>;
