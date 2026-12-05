//! `Egulias\EmailValidator\Warning`: what an email has that the RFCs only allow with a warning

pub mod warning;
pub mod address_literal;
pub mod cfws_near_at;
pub mod cfws_with_fws;
pub mod comment;
pub mod deprecated_comment;
pub mod domain_literal;
pub mod email_too_long;
pub mod ipv6_bad_char;
pub mod ipv6_colon_end;
pub mod ipv6_colon_start;
pub mod ipv6_deprecated;
pub mod ipv6_double_colon;
pub mod ipv6_group_count;
pub mod ipv6_max_groups;
pub mod local_too_long;
pub mod no_dnsmx_record;
pub mod obsolete_dtext;
pub mod quoted_part;
pub mod quoted_string;
pub mod tld;

pub use warning::{Warning, Warnings};
