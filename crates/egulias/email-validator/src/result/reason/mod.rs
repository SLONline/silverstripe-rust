//! `Egulias\EmailValidator\Result\Reason`: the reasons an email is invalid

pub mod reason;
pub mod atext_after_cfws;
pub mod crlf_at_the_end;
pub mod crlfx2;
pub mod cr_no_lf;
pub mod char_not_allowed;
pub mod comma_in_domain;
pub mod comments_in_id_right;
pub mod consecutive_at;
pub mod consecutive_dot;
pub mod domain_accepts_no_mail;
pub mod domain_hyphened;
pub mod domain_too_long;
pub mod dot_at_end;
pub mod dot_at_start;
pub mod empty_reason;
pub mod exception_found;
pub mod expecting_atext;
pub mod expecting_ctext;
pub mod expecting_dtext;
pub mod expecting_domain_literal_close;
pub mod label_too_long;
pub mod local_or_reserved_domain;
pub mod no_dns_record;
pub mod no_domain_part;
pub mod no_local_part;
pub mod rfc_warnings;
pub mod spoof_email;
pub mod un_opened_comment;
pub mod unable_to_get_dns_record;
pub mod unclosed_comment;
pub mod unclosed_quoted_string;
pub mod unusual_elements;

pub use reason::Reason;
