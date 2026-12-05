//! silverstripe/template-engine – `.ss` templates (SSTemplateParser, SSTemplateEngine, ScopeManager).
//! framework renders through the `framework::view::template_engine::TemplateEngine` trait.

pub mod basic_iterator_support;
pub mod exception;
pub mod scope_manager;
pub mod ss_template_engine;
pub mod ss_template_parser;
pub mod template_iterator_provider;
pub mod template_parser;

pub use basic_iterator_support::BasicIteratorSupport;
pub use ss_template_engine::SSTemplateEngine;
pub use ss_template_parser::SSTemplateParser;

#[cfg(test)]
mod tests;
