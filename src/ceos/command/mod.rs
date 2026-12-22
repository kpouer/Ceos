use crate::ceos::buffer::Buffer;
use crate::ceos::gui::textpane::renderer::Renderer;
use std::fmt::{Debug, Display};

pub(crate) mod direct;
pub(crate) mod filter;
pub(crate) mod save_action;
pub mod search;

pub(crate) trait Action: Debug {
    fn execute(&self, buffer: &mut Buffer);
}

pub(crate) trait Command: Action + Renderer + Display {}
