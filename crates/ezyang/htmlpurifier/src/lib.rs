//! Port of ezyang/htmlpurifier 4.19.1 (HTML Purifier, LGPL-2.1-or-later) to Rust.
//!
//! One PHP class maps to one struct in a file of the same name: `HTMLPurifier_AttrDef_CSS_Color` is
//! `attr_def::css::color::Color`. PHP inheritance is expressed with traits and composition.

#![allow(clippy::module_inception)]

pub mod arborize;
pub mod attr_collections;
pub mod attr_def;
pub mod attr_transform;
pub mod attr_types;
pub mod attr_validator;
pub mod child_def;
pub mod config;
pub mod config_schema;
pub mod content_sets;
pub mod context;
pub mod css_definition;
pub mod definition;
pub mod doctype;
pub mod doctype_registry;
pub mod element_def;
pub mod encoder;
pub mod entity_lookup;
pub mod entity_parser;
pub mod error_collector;
pub mod error_struct;
pub mod exception;
pub mod filter;
pub mod generator;
pub mod html_definition;
pub mod html_module;
pub mod html_module_manager;
pub mod htmlpurifier;
pub mod id_accumulator;
pub mod injector;
pub mod language;
pub mod language_factory;
pub mod length;
#[doc(hidden)]
pub mod libxml;
pub mod lexer;
pub mod node;
pub mod percent_encoder;
pub mod php;
pub mod php_ini;
pub mod property_list;
pub mod queue;
pub mod strategy;
pub mod tag_transform;
pub mod token;
pub mod token_factory;
pub mod unit_converter;
pub mod uri;
pub mod uri_definition;
pub mod uri_filter;
pub mod uri_parser;
pub mod uri_scheme;
pub mod uri_scheme_registry;
pub mod var_parser;
pub mod var_parser_exception;
pub mod zipper;

pub use config::{Config, ConfigInput};
pub use htmlpurifier::{HTMLPurifier, VERSION};
