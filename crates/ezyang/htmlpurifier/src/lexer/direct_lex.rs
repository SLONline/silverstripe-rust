//! `HTMLPurifier_Lexer_DirectLex`: our in-house implementation of a parser.
//!
//! A pure PHP parser, DirectLex has absolutely no dependencies, making it a reasonably good default for
//! PHP4.  Uses regular expressions and string functions.
//!
//! Todo: Reread XML spec and document differences.

use std::sync::OnceLock;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::language::MessageArg;
use crate::lexer::{Lexer, LexerBase};
use crate::php::{self, Key, Level, PArray, Quotes, Value};
use crate::token::{self, TokenRef};

/// Whitespace characters for str(c)spn.
const WHITESPACE: &str = "\x20\x09\x0D\x0A";

/// `HTMLPurifier_Lexer_DirectLex`
#[derive(Default)]
pub struct DirectLex {
    base: LexerBase,
}

/// `substr($s, $start, $len)` on byte offsets
fn sub(s: &str, start: usize, len: Option<usize>) -> String {
    let b = s.as_bytes();
    let start = start.min(b.len());
    let end = match len {
        Some(l) => (start + l).min(b.len()),
        None => b.len(),
    };
    String::from_utf8_lossy(&b[start..end]).into_owned()
}

/// `substr_count($s, $n, $offset, $length)`
fn count_in(s: &str, needle: u8, offset: usize, length: usize) -> i64 {
    let b = s.as_bytes();
    let end = (offset + length).min(b.len());
    b[offset.min(end)..end].iter().filter(|c| **c == needle).count() as i64
}

/// `strpos($s, $n, $offset)` on bytes
fn strpos(s: &str, needle: &str, offset: usize) -> Option<usize> {
    if offset > s.len() {
        return None;
    }
    php::find_bytes(&s.as_bytes()[offset..], needle.as_bytes()).map(|p| p + offset)
}

fn send(context: &Context, e: bool, level: Level, msg: &str) {
    if e {
        context.error_collector.get().borrow_mut().send(context, level, msg, Vec::<MessageArg>::new());
    }
}

impl DirectLex {
    /// `new HTMLPurifier_Lexer_DirectLex()`
    pub fn new() -> Self {
        DirectLex { base: LexerBase::new() }
    }

    /// Callback function for script CDATA fudge
    fn script_callback(c: &regex::Captures) -> String {
        format!("{}{}{}", &c[1], php::htmlspecialchars(&c[2], Quotes::Compat), &c[3])
    }

    /// Takes the inside of an HTML tag and makes an assoc array of attributes.
    pub fn parse_attribute_string(&self, string: &str, config: &Config, context: &Context) -> PArray<String> {
        let mut string = string.to_string(); // quick typecast

        if string.is_empty() {
            return PArray::new();
        } // no attributes

        let e = config.get_bool("Core.CollectErrors");

        // let's see if we can abort as quickly as possible
        // one equal sign, no spaces => one attribute
        let num_equal = php::substr_count(&string, "=");
        let has_space = strpos(&string, " ", 0).is_some_and(|p| p != 0);
        if num_equal == 0 && !has_space {
            // bool attribute
            let mut a = PArray::new();
            a.set(Key::from_str(&string), string.clone());
            return a;
        } else if num_equal == 1 && !has_space {
            // only one attribute
            let (key, quoted_value) = string.split_once('=').unwrap();
            let quoted_value = php::trim(quoted_value);
            if key.is_empty() || key == "0" {
                send(context, e, Level::Error, "Lexer: Missing attribute key");
                return PArray::new();
            }
            let mut a = PArray::new();
            if quoted_value.is_empty() || quoted_value == "0" {
                a.set(Key::from_str(key), String::new());
                return a;
            }
            let qb = quoted_value.as_bytes();
            let first_char = qb[0];
            let last_char = qb[qb.len() - 1];

            let same_quote = first_char == last_char;
            let open_quote = first_char == b'"' || first_char == b'\'';

            let value = if same_quote && open_quote {
                // well behaved
                sub(quoted_value, 1, Some(qb.len().saturating_sub(2)))
            } else {
                // not well behaved
                if open_quote {
                    send(context, e, Level::Error, "Lexer: Missing end quote");
                    sub(quoted_value, 1, None)
                } else {
                    quoted_value.to_string()
                }
            };
            a.set(Key::from_str(key), self.base.parse_attr(&value, config));
            return a;
        }

        // setup loop environment
        let mut array: PArray<String> = PArray::new(); // return assoc array of attributes
        let mut cursor: usize = 0; // current position in string (moves forward)
        let size = string.len(); // size of the string (stays the same)

        // if we have unquoted attributes, the parser expects a terminating
        // space, so let's guarantee that there's always a terminating space.
        string.push(' ');

        let mut old_cursor: i64 = -1;
        while cursor < size {
            if old_cursor >= cursor as i64 {
                php::throw("Exception", "Infinite loop detected");
            }
            old_cursor = cursor as i64;

            cursor += php::strspn(&string, WHITESPACE, cursor);
            // grab the key

            let key_begin = cursor; //we're currently at the start of the key

            // scroll past all characters that are the key (not whitespace or =)
            cursor += php::strcspn(&string, "\x20\x09\x0D\x0A=", cursor);

            let key_end = cursor; // now at the end of the key

            let key = sub(&string, key_begin, Some(key_end - key_begin));

            if key.is_empty() || key == "0" {
                send(context, e, Level::Error, "Lexer: Missing attribute key");
                cursor += 1 + php::strcspn(&string, WHITESPACE, cursor + 1); // prevent infinite loop
                continue; // empty key
            }

            // scroll past all whitespace
            cursor += php::strspn(&string, WHITESPACE, cursor);

            if cursor >= size {
                array.set(Key::from_str(&key), key.clone());
                break;
            }

            // if the next character is an equal sign, we've got a regular
            // pair, otherwise, it's a bool attribute
            let first_char = string.as_bytes()[cursor];

            if first_char == b'=' {
                // key="value"

                cursor += 1;
                cursor += php::strspn(&string, WHITESPACE, cursor);

                // we might be in front of a quote right now

                let char_ = string.as_bytes().get(cursor).copied();

                let value_begin;
                let mut value_end;
                let mut found = true;
                if char_ == Some(b'"') || char_ == Some(b'\'') {
                    // it's quoted, end bound is $char
                    cursor += 1;
                    value_begin = cursor;
                    match strpos(&string, &(char_.unwrap() as char).to_string(), cursor) {
                        Some(p) => cursor = p,
                        None => found = false,
                    }
                    value_end = cursor;
                } else {
                    // it's not quoted, end bound is whitespace
                    value_begin = cursor;
                    cursor += php::strcspn(&string, WHITESPACE, cursor);
                    value_end = cursor;
                }

                // we reached a premature end
                if !found {
                    cursor = size;
                    value_end = cursor;
                }

                let value = sub(&string, value_begin, Some(value_end.saturating_sub(value_begin)));
                array.set(Key::from_str(&key), self.base.parse_attr(&value, config));
                cursor += 1;
            } else {
                // boolattr
                if !key.is_empty() {
                    array.set(Key::from_str(&key), key.clone());
                } else {
                    // purely theoretical
                    send(context, e, Level::Error, "Lexer: Missing attribute key");
                }
            }
        }
        array
    }
}

impl Lexer for DirectLex {
    fn tracks_line_numbers(&self) -> bool {
        true
    }

    /// Lexes an HTML string into tokens.
    fn tokenize_html(&self, html: &str, config: &Config, context: &Context) -> Vec<TokenRef> {
        let mut html = html.to_string();
        // special normalization for script tags without any armor
        // our "armor" heurstic is a < sign any number of whitespaces after
        // the first script tag
        if config.get_bool("HTML.Trusted") {
            static R: OnceLock<Regex> = OnceLock::new();
            let r = R.get_or_init(|| Regex::new(r"(?si)(<script[^>]*>)([\t\n\x0B\x0C\r ]*[^<].+?)(</script>)").unwrap());
            html = r.replace_all(&html, |c: &regex::Captures| Self::script_callback(c)).into_owned();
        }

        let html = self.base.normalize(&html, config, context);

        let mut cursor: usize = 0; // our location in the text
        let mut inside_tag = false; // whether or not we're parsing the inside of a tag
        let mut array: Vec<TokenRef> = Vec::new(); // result array

        // This is also treated to mean maintain *column* numbers too
        let maintain_line_numbers = match config.get("Core.MaintainLineNumbers") {
            Value::Null => config.get_bool("Core.CollectErrors"),
            v => v.truthy(),
        };

        let mut current_line: i64;
        let mut current_col: i64;
        let length = html.len();
        if maintain_line_numbers {
            current_line = 1;
            current_col = 0;
        } else {
            current_line = 0;
            current_col = 0;
        }
        let sync = |line: i64, col: i64| {
            if maintain_line_numbers {
                context.current_line.set(Some(line));
                context.current_col.set(Some(col));
            }
        };
        context.current_line.register(if maintain_line_numbers { Some(current_line) } else { None });
        context.current_col.register(if maintain_line_numbers { Some(current_col) } else { None });
        let nl = b'\n';
        // how often to manually recalculate. This will ALWAYS be right,
        // but it's pretty wasteful. Set to 0 to turn off
        let synchronize_interval = config.get("Core.DirectLexLineNumberSyncInterval");
        let synchronize_interval = match synchronize_interval {
            Value::Int(i) => i,
            v => v.to_php_string().parse().unwrap_or(0),
        };

        let e = config.get_bool("Core.CollectErrors");

        let position = |t: &TokenRef, line: i64, col: i64| {
            if maintain_line_numbers {
                t.borrow_mut().raw_position(line, col);
            }
        };

        // for testing synchronization
        let mut loops: i64 = 0;

        let hb = html.as_bytes();
        loop {
            loops += 1;
            // $cursor is either at the start of a token, or inside of
            // a tag (i.e. there was a < immediately before it), as indicated
            // by $inside_tag

            if maintain_line_numbers {
                // $rcursor, however, is always at the start of a token.
                let rcursor = cursor as i64 - inside_tag as i64;

                // Column number is cheap, so we calculate it every round.
                // We're interested at the *end* of the newline string, so
                // we need to add strlen($nl) == 1 to $nl_pos before subtracting it
                // from our "rcursor" position.
                let upto = if rcursor < 0 { None } else { Some(rcursor as usize) };
                let nl_pos = upto.and_then(|u| hb[..(u + 1).min(hb.len())].iter().rposition(|c| *c == nl));
                current_col = rcursor - nl_pos.map(|p| p as i64 + 1).unwrap_or(0);

                // recalculate lines
                if synchronize_interval != 0 // synchronization is on
                    && cursor > 0 // cursor is further than zero
                    && loops % synchronize_interval == 0
                {
                    // time to synchronize!
                    current_line = 1 + count_in(&html, nl, 0, cursor);
                }
                sync(current_line, current_col);
            }

            let position_next_lt = strpos(&html, "<", cursor);
            let position_next_gt = strpos(&html, ">", cursor);

            // triggers on "<b>asdf</b>" but not "asdf <b></b>"
            // special case to set up context
            if position_next_lt == Some(cursor) {
                inside_tag = true;
                cursor += 1;
            }

            if !inside_tag && position_next_lt.is_some() {
                let lt = position_next_lt.unwrap();
                // We are not inside tag and there still is another tag to parse
                let token = token::text::make(&self.base.parse_text(&sub(&html, cursor, Some(lt - cursor)), config));
                if maintain_line_numbers {
                    position(&token, current_line, current_col);
                    current_line += count_in(&html, nl, cursor, lt - cursor);
                }
                array.push(token);
                cursor = lt + 1;
                inside_tag = true;
                continue;
            } else if !inside_tag {
                // We are not inside tag but there are no more tags
                // If we're already at the end, break
                if cursor == html.len() {
                    break;
                }
                // Create Text of rest of string
                let token = token::text::make(&self.base.parse_text(&sub(&html, cursor, None), config));
                if maintain_line_numbers {
                    position(&token, current_line, current_col);
                }
                array.push(token);
                break;
            } else if inside_tag && position_next_gt.is_some() {
                let gt = position_next_gt.unwrap();
                // We are in tag and it is well formed
                // Grab the internals of the tag
                let mut strlen_segment = gt as i64 - cursor as i64;

                if strlen_segment < 1 {
                    // there's nothing to process!
                    let _token = token::text::make("<");
                    cursor += 1;
                    continue;
                }

                let mut segment = sub(&html, cursor, Some(strlen_segment as usize));

                // Check if it's a comment
                if segment.starts_with("!--") {
                    // re-determine segment length, looking for -->
                    let mut position_comment_end = strpos(&html, "-->", cursor);
                    let end;
                    if position_comment_end.is_none() {
                        // uh oh, we have a comment that extends to
                        // infinity. Can't be helped: set comment
                        // end position to end of string
                        send(context, e, Level::Warning, "Lexer: Unclosed comment");
                        position_comment_end = Some(html.len());
                        end = true;
                    } else {
                        end = false;
                    }
                    let position_comment_end = position_comment_end.unwrap();
                    let strlen_segment = position_comment_end - cursor;
                    let segment = sub(&html, cursor, Some(strlen_segment));
                    let token = token::comment::make(&sub(&segment, 3, Some(strlen_segment.saturating_sub(3))));
                    if maintain_line_numbers {
                        position(&token, current_line, current_col);
                        current_line += count_in(&html, nl, cursor, strlen_segment);
                    }
                    array.push(token);
                    cursor = if end { position_comment_end } else { position_comment_end + 3 };
                    inside_tag = false;
                    continue;
                }

                // Check if it's an end tag
                let is_end_tag = segment.starts_with('/');
                if is_end_tag {
                    let type_ = sub(&segment, 1, None);
                    let token = token::end::make(&type_);
                    if maintain_line_numbers {
                        position(&token, current_line, current_col);
                        current_line += count_in(&html, nl, cursor, gt - cursor);
                    }
                    array.push(token);
                    inside_tag = false;
                    cursor = gt + 1;
                    continue;
                }

                // Check leading character is alnum, if not, we may
                // have accidently grabbed an emoticon. Translate into
                // text and go our merry way
                if !segment.as_bytes()[0].is_ascii_alphabetic() {
                    // XXX this is a bit of a hack
                    send(context, e, Level::Notice, "Lexer: Unescaped lt");
                    let token = token::text::make("<");
                    if maintain_line_numbers {
                        position(&token, current_line, current_col);
                        current_line += count_in(&html, nl, cursor, gt - cursor);
                    }
                    array.push(token);
                    inside_tag = false;
                    continue;
                }

                // Check if it is explicitly self closing, if so, remove
                // trailing slash. Remember, we could have a tag like <br>, so
                // any later token processing scripts must convert improperly
                // classified EmptyTags from StartTags.
                let is_self_closing = php::strrpos(&segment, "/").is_some_and(|p| p as i64 == strlen_segment - 1);
                if is_self_closing {
                    strlen_segment -= 1;
                    segment = sub(&segment, 0, Some(strlen_segment as usize));
                }

                // Check if there are any attributes
                let position_first_space = php::strcspn(&segment, WHITESPACE, 0);

                if position_first_space as i64 >= strlen_segment {
                    let token = if is_self_closing {
                        token::empty::make(&segment, PArray::new())
                    } else {
                        token::start::make(&segment, PArray::new())
                    };
                    if maintain_line_numbers {
                        position(&token, current_line, current_col);
                        current_line += count_in(&html, nl, cursor, gt - cursor);
                    }
                    array.push(token);
                    inside_tag = false;
                    cursor = gt + 1;
                    continue;
                }

                // Grab out all the data
                let type_ = sub(&segment, 0, Some(position_first_space));
                let attribute_string = php::trim(&sub(&segment, position_first_space, None)).to_string();
                let attr = if !attribute_string.is_empty() && attribute_string != "0" {
                    self.parse_attribute_string(&attribute_string, config, context)
                } else {
                    PArray::new()
                };

                let token = if is_self_closing { token::empty::make(&type_, attr) } else { token::start::make(&type_, attr) };
                if maintain_line_numbers {
                    position(&token, current_line, current_col);
                    current_line += count_in(&html, nl, cursor, gt - cursor);
                }
                array.push(token);
                cursor = gt + 1;
                inside_tag = false;
                continue;
            } else {
                // inside tag, but there's no ending > sign
                send(context, e, Level::Warning, "Lexer: Missing gt");
                let token = token::text::make(&format!("<{}", self.base.parse_text(&sub(&html, cursor, None), config)));
                if maintain_line_numbers {
                    position(&token, current_line, current_col);
                }
                // no cursor scroll? Hmm...
                array.push(token);
                break;
            }
        }
        let _ = length;

        context.current_line.destroy();
        context.current_col.destroy();
        array
    }
}
