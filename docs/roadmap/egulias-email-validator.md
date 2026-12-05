# egulias/email-validator

Classes of `vendor/egulias/email-validator` (4.0.5) for the Symfony `Email` constraint in strict mode
(`SilverStripe\Core\Validation\FieldValidation\EmailFieldValidator`): EmailValidator with
NoRFCWarningsValidation. `[x]` = ported 1:1 and verified against PHP, `[ ]` = missing. DNS, spoof, Message-ID and
combined validations are not used by SilverStripe; they are here for package completeness.

Verification: `crates/egulias/email-validator/tests/compare_php.rs` (EMAILS_IN/EMAILS_OUT) against
`EmailValidator::isValid($e, new NoRFCWarningsValidation())` in PHP 8.5: validity, error code and description and
all warnings match on 40,102 addresses (20,102 random edge cases, 20,000 realistic ones).

Rest of the package: `tools/egulias-extra-compare.sh [N] [seed]` (test `compare_extra_php.rs`) compares
NoRFCWarningsValidation, MessageIDValidation, MultipleValidationWithAnd (both modes), SpoofCheckValidation and
DNSCheckValidation over faked DNS records (`tools/egulias-dns-table.json`) with PHP 8.5 (intl with ICU 57):
validity, result class, code, description, MultipleErrors reasons and warnings match on 3 × 30,028 inputs
(seeds 5, 11, 23).

- [x] `Egulias\EmailValidator\EmailLexer` → `crates/egulias/email-validator/src/email_lexer.rs`
- [x] `Egulias\EmailValidator\EmailParser` → `crates/egulias/email-validator/src/email_parser.rs`
- [x] `Egulias\EmailValidator\EmailValidator` → `crates/egulias/email-validator/src/email_validator.rs`
- [x] `Egulias\EmailValidator\MessageIDParser` → `crates/egulias/email-validator/src/message_id_parser.rs` — copy of EmailParser with IDLeftPart/IDRightPart (flags `id_left`/`id_right` in LocalPart/DomainPart)
- [x] `Egulias\EmailValidator\Parser` → `crates/egulias/email-validator/src/parser_base.rs`
- [x] `Egulias\EmailValidator\Parser\Comment` → `crates/egulias/email-validator/src/parser/comment.rs`
- [x] `Egulias\EmailValidator\Parser\CommentStrategy\CommentStrategy` → `crates/egulias/email-validator/src/parser/comment_strategy/comment_strategy.rs`
- [x] `Egulias\EmailValidator\Parser\CommentStrategy\DomainComment` → `crates/egulias/email-validator/src/parser/comment_strategy/domain_comment.rs`
- [x] `Egulias\EmailValidator\Parser\CommentStrategy\LocalComment` → `crates/egulias/email-validator/src/parser/comment_strategy/local_comment.rs`
- [x] `Egulias\EmailValidator\Parser\DomainLiteral` → `crates/egulias/email-validator/src/parser/domain_literal.rs`
- [x] `Egulias\EmailValidator\Parser\DomainPart` → `crates/egulias/email-validator/src/parser/domain_part.rs`
- [x] `Egulias\EmailValidator\Parser\DoubleQuote` → `crates/egulias/email-validator/src/parser/double_quote.rs`
- [x] `Egulias\EmailValidator\Parser\FoldingWhiteSpace` → `crates/egulias/email-validator/src/parser/folding_white_space.rs`
- [x] `Egulias\EmailValidator\Parser\IDLeftPart` → `crates/egulias/email-validator/src/parser/id_left_part.rs` — flag `id_left` in LocalPart (comments → CommentsInIDRight)
- [x] `Egulias\EmailValidator\Parser\IDRightPart` → `crates/egulias/email-validator/src/parser/id_right_part.rs` — flag `id_right` in DomainPart (validateTokens)
- [x] `Egulias\EmailValidator\Parser\LocalPart` → `crates/egulias/email-validator/src/parser/local_part.rs`
- [x] `Egulias\EmailValidator\Parser\PartParser` → `crates/egulias/email-validator/src/parser/part_parser.rs`
- [x] `Egulias\EmailValidator\Result\InvalidEmail` → `crates/egulias/email-validator/src/result/invalid_email.rs`
- [x] `Egulias\EmailValidator\Result\MultipleErrors` → `crates/egulias/email-validator/src/result/multiple_errors.rs` — `Kind::MultipleErrors` in InvalidEmail, constructor `new()`
- [x] `Egulias\EmailValidator\Result\Reason\AtextAfterCFWS` → `crates/egulias/email-validator/src/result/reason/atext_after_cfws.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\CRLFAtTheEnd` → `crates/egulias/email-validator/src/result/reason/crlf_at_the_end.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\CRLFX2` → `crates/egulias/email-validator/src/result/reason/crlfx2.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\CRNoLF` → `crates/egulias/email-validator/src/result/reason/cr_no_lf.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\CharNotAllowed` → `crates/egulias/email-validator/src/result/reason/char_not_allowed.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\CommaInDomain` → `crates/egulias/email-validator/src/result/reason/comma_in_domain.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\CommentsInIDRight` → `crates/egulias/email-validator/src/result/reason/comments_in_id_right.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ConsecutiveAt` → `crates/egulias/email-validator/src/result/reason/consecutive_at.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ConsecutiveDot` → `crates/egulias/email-validator/src/result/reason/consecutive_dot.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\DetailedReason` → `crates/egulias/email-validator/src/result/reason/reason.rs` — together with Reason (subclass constructors with details)
- [x] `Egulias\EmailValidator\Result\Reason\DomainAcceptsNoMail` → `crates/egulias/email-validator/src/result/reason/domain_accepts_no_mail.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\DomainHyphened` → `crates/egulias/email-validator/src/result/reason/domain_hyphened.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\DomainTooLong` → `crates/egulias/email-validator/src/result/reason/domain_too_long.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\DotAtEnd` → `crates/egulias/email-validator/src/result/reason/dot_at_end.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\DotAtStart` → `crates/egulias/email-validator/src/result/reason/dot_at_start.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\EmptyReason` → `crates/egulias/email-validator/src/result/reason/empty_reason.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ExceptionFound` → `crates/egulias/email-validator/src/result/reason/exception_found.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ExpectingATEXT` → `crates/egulias/email-validator/src/result/reason/expecting_atext.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ExpectingCTEXT` → `crates/egulias/email-validator/src/result/reason/expecting_ctext.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ExpectingDTEXT` → `crates/egulias/email-validator/src/result/reason/expecting_dtext.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\ExpectingDomainLiteralClose` → `crates/egulias/email-validator/src/result/reason/expecting_domain_literal_close.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\LabelTooLong` → `crates/egulias/email-validator/src/result/reason/label_too_long.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\LocalOrReservedDomain` → `crates/egulias/email-validator/src/result/reason/local_or_reserved_domain.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\NoDNSRecord` → `crates/egulias/email-validator/src/result/reason/no_dns_record.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\NoDomainPart` → `crates/egulias/email-validator/src/result/reason/no_domain_part.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\NoLocalPart` → `crates/egulias/email-validator/src/result/reason/no_local_part.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\RFCWarnings` → `crates/egulias/email-validator/src/result/reason/rfc_warnings.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\Reason` → `crates/egulias/email-validator/src/result/reason/reason.rs`
- [x] `Egulias\EmailValidator\Result\Reason\SpoofEmail` → `crates/egulias/email-validator/src/result/reason/spoof_email.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\UnOpenedComment` → `crates/egulias/email-validator/src/result/reason/un_opened_comment.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\UnableToGetDNSRecord` → `crates/egulias/email-validator/src/result/reason/unable_to_get_dns_record.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\UnclosedComment` → `crates/egulias/email-validator/src/result/reason/unclosed_comment.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\UnclosedQuotedString` → `crates/egulias/email-validator/src/result/reason/unclosed_quoted_string.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Reason\UnusualElements` → `crates/egulias/email-validator/src/result/reason/unusual_elements.rs` — constructor `new()` over `Reason`
- [x] `Egulias\EmailValidator\Result\Result` → `crates/egulias/email-validator/src/result/result.rs`
- [x] `Egulias\EmailValidator\Result\SpoofEmail` → `crates/egulias/email-validator/src/result/spoof_email.rs` — `Kind::SpoofEmail` in InvalidEmail, constructor `new()`
- [x] `Egulias\EmailValidator\Result\ValidEmail` → `crates/egulias/email-validator/src/result/valid_email.rs`
- [x] `Egulias\EmailValidator\Validation\DNSCheckValidation` → `crates/egulias/email-validator/src/validation/dns_check_validation.rs` — idn_to_ascii() as in ICU 57 (`src/idn.rs`)
- [x] `Egulias\EmailValidator\Validation\DNSGetRecordWrapper` → `crates/egulias/email-validator/src/validation/dns_get_record_wrapper.rs` — own DNS client (UDP/TCP, /etc/resolv.conf); trait `DNSGetRecord` for faking
- [x] `Egulias\EmailValidator\Validation\DNSRecords` → `crates/egulias/email-validator/src/validation/dns_records.rs`
- [x] `Egulias\EmailValidator\Validation\EmailValidation` → `crates/egulias/email-validator/src/validation/email_validation.rs`
- [x] `Egulias\EmailValidator\Validation\Exception\EmptyValidationList` → `crates/egulias/email-validator/src/validation/exception/empty_validation_list.rs`
- [x] `Egulias\EmailValidator\Validation\Extra\SpoofCheckValidation` → `crates/egulias/email-validator/src/validation/extra/spoof_check_validation.rs` — Spoofchecker as in ICU 57 in PHP 8.5 (`extra/spoofchecker.rs`): SINGLE_SCRIPT = restriction level HIGHLY_RESTRICTIVE, scripts from icu_properties + the ICU57_COMMON list (tools/egulias-scx-icu57.php)
- [x] `Egulias\EmailValidator\Validation\MessageIDValidation` → `crates/egulias/email-validator/src/validation/message_id_validation.rs`
- [x] `Egulias\EmailValidator\Validation\MultipleValidationWithAnd` → `crates/egulias/email-validator/src/validation/multiple_validation_with_and.rs`
- [x] `Egulias\EmailValidator\Validation\NoRFCWarningsValidation` → `crates/egulias/email-validator/src/validation/no_rfc_warnings_validation.rs`
- [x] `Egulias\EmailValidator\Validation\RFCValidation` → `crates/egulias/email-validator/src/validation/rfc_validation.rs`
- [x] `Egulias\EmailValidator\Warning\AddressLiteral` → `crates/egulias/email-validator/src/warning/address_literal.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\CFWSNearAt` → `crates/egulias/email-validator/src/warning/cfws_near_at.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\CFWSWithFWS` → `crates/egulias/email-validator/src/warning/cfws_with_fws.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\Comment` → `crates/egulias/email-validator/src/warning/comment.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\DeprecatedComment` → `crates/egulias/email-validator/src/warning/deprecated_comment.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\DomainLiteral` → `crates/egulias/email-validator/src/warning/domain_literal.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\EmailTooLong` → `crates/egulias/email-validator/src/warning/email_too_long.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6BadChar` → `crates/egulias/email-validator/src/warning/ipv6_bad_char.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6ColonEnd` → `crates/egulias/email-validator/src/warning/ipv6_colon_end.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6ColonStart` → `crates/egulias/email-validator/src/warning/ipv6_colon_start.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6Deprecated` → `crates/egulias/email-validator/src/warning/ipv6_deprecated.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6DoubleColon` → `crates/egulias/email-validator/src/warning/ipv6_double_colon.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6GroupCount` → `crates/egulias/email-validator/src/warning/ipv6_group_count.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\IPV6MaxGroups` → `crates/egulias/email-validator/src/warning/ipv6_max_groups.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\LocalTooLong` → `crates/egulias/email-validator/src/warning/local_too_long.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\NoDNSMXRecord` → `crates/egulias/email-validator/src/warning/no_dnsmx_record.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\ObsoleteDTEXT` → `crates/egulias/email-validator/src/warning/obsolete_dtext.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\QuotedPart` → `crates/egulias/email-validator/src/warning/quoted_part.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\QuotedString` → `crates/egulias/email-validator/src/warning/quoted_string.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\TLD` → `crates/egulias/email-validator/src/warning/tld.rs` — constructor `new()` over `Warning`
- [x] `Egulias\EmailValidator\Warning\Warning` → `crates/egulias/email-validator/src/warning/warning.rs`
