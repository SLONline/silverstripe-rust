//! `Egulias\EmailValidator\Parser`: the parsers of the parts of an email

pub mod comment;
pub mod comment_strategy;
pub mod domain_literal;
pub mod domain_part;
pub mod double_quote;
pub mod folding_white_space;
pub mod id_left_part;
pub mod id_right_part;
pub mod local_part;
pub mod part_parser;
