//! `HTMLPurifier_Strategy_RemoveForeignElements`: removes all unrecognized tags from the list of tokens.
//!
//! This strategy iterates through all the tokens and removes unrecognized tokens. If a token is not
//! recognized but a TagTransform is defined for that element, the element will be transformed
//! accordingly.

use crate::attr_transform::isset;
use crate::attr_validator::AttrValidator;
use crate::config::Config;
use crate::context::Context;
use crate::generator::Generator;
use crate::language::MessageArg;
use crate::php::{self, Level, Value};
use crate::strategy::Strategy;
use crate::token::{self, TokenRef};

/// `HTMLPurifier_Strategy_RemoveForeignElements`
#[derive(Default)]
pub struct RemoveForeignElements;

impl Strategy for RemoveForeignElements {
    fn execute(&mut self, tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef> {
        let definition = config.get_html_definition();
        let generator = Generator::new(config, context);
        let mut result = Vec::new();

        let escape_invalid_tags = config.get_bool("Core.EscapeInvalidTags");
        let remove_invalid_img = config.get_bool("Core.RemoveInvalidImg");

        // currently only used to determine if comments should be kept
        let trusted = config.get_bool("HTML.Trusted");
        let comment_lookup = config.get_lookup("HTML.AllowedComments");
        let comment_regexp = config.get_opt_str("HTML.AllowedCommentsRegexp");
        let check_comments = !comment_lookup.is_empty() || comment_regexp.is_some();

        let remove_script_contents = config.get("Core.RemoveScriptContents");
        let mut hidden_elements = config.get_lookup("Core.HiddenElements");

        // remove script contents compatibility
        if matches!(remove_script_contents, Value::Bool(true)) {
            hidden_elements.set("script", true);
        } else {
            elseif_false(&remove_script_contents, &mut hidden_elements);
        }

        let attr_validator = AttrValidator::new();

        // removes tokens until it reaches a closing tag with its value
        let mut remove_until: Option<String> = None;

        // converts comments into text tokens when this is equal to a tag name
        let mut textify_comments: Option<String> = None;

        context.current_token.register(None);

        let e = if config.get_bool("Core.CollectErrors") { Some(context.error_collector.get()) } else { None };
        let send = |level: Level, msg: &str, args: Vec<MessageArg>| {
            if let Some(e) = &e {
                e.borrow_mut().send(context, level, msg, args);
            }
        };

        for token in tokens {
            let mut token = token;
            context.current_token.set(Some(token.clone()));
            if let Some(until) = &remove_until {
                let t = token.borrow();
                if !t.is_tag || t.name != *until {
                    continue;
                }
            }
            let is_tag = token.borrow().is_tag;
            if is_tag {
                // DEFINITION CALL

                // before any processing, try to transform the element
                let name = token.borrow().name.clone();
                if let Some(transform) = definition.info_tag_transform.get_s(&name) {
                    let original_name = name.clone();
                    // there is a transformation for this tag
                    // DEFINITION CALL
                    let new = transform.transform(&token.borrow(), config, context);
                    token = new.into_ref();
                    context.current_token.set(Some(token.clone()));
                    send(Level::Notice, "Strategy_RemoveForeignElements: Tag transform", vec![MessageArg::Str(original_name)]);
                }

                let name = token.borrow().name.clone();
                if let Some(element) = definition.info.get_s(&name) {
                    // mostly everything's good, but
                    // we need to make sure required attributes are in order
                    let is_start_or_empty = {
                        let t = token.borrow();
                        t.is_start() || t.is_empty()
                    };
                    if is_start_or_empty
                        && !element.required_attr.is_empty()
                        && (name != "img" || remove_invalid_img) // ensure config option still works
                    {
                        attr_validator.validate_token(&token, config, context);
                        let mut ok = true;
                        let mut missing = String::new();
                        for attr_name in &element.required_attr {
                            if !isset(&token.borrow().attr, attr_name) {
                                ok = false;
                                missing = attr_name.clone();
                                break;
                            }
                        }
                        if !ok {
                            send(
                                Level::Error,
                                "Strategy_RemoveForeignElements: Missing required attribute",
                                vec![MessageArg::Str(missing)],
                            );
                            continue;
                        }
                        token.borrow_mut().armor.set("ValidateAttributes", true);
                    }

                    let (is_start, is_end) = {
                        let t = token.borrow();
                        (t.is_start(), t.is_end())
                    };
                    if hidden_elements.has_s(&name) && is_start {
                        textify_comments = Some(name.clone());
                    } else if textify_comments.as_deref() == Some(name.as_str()) && is_end {
                        textify_comments = None;
                    }
                } else if escape_invalid_tags {
                    // invalid tag, generate HTML representation and insert in
                    send(Level::Warning, "Strategy_RemoveForeignElements: Foreign element to text", Vec::new());
                    let html = generator.generate_from_token(&token.borrow());
                    token = token::text::make(&html);
                    context.current_token.set(Some(token.clone()));
                } else {
                    // check if we need to destroy all of the tag's children
                    // CAN BE GENERICIZED
                    if hidden_elements.has_s(&name) {
                        let (is_start, is_empty) = {
                            let t = token.borrow();
                            (t.is_start(), t.is_empty())
                        };
                        if is_start {
                            remove_until = Some(name.clone());
                        } else if is_empty {
                            // do nothing: we're still looking
                        } else {
                            remove_until = None;
                        }
                        send(Level::Error, "Strategy_RemoveForeignElements: Foreign meta element removed", Vec::new());
                    } else {
                        send(Level::Error, "Strategy_RemoveForeignElements: Foreign element removed", Vec::new());
                    }
                    continue;
                }
            } else if token.borrow().is_comment() {
                // textify comments in script tags when they are allowed
                if textify_comments.is_some() {
                    let data = token.borrow().data.clone();
                    token = token::text::make(&data);
                    context.current_token.set(Some(token.clone()));
                } else if trusted || check_comments {
                    // always cleanup comments
                    let mut trailing_hyphen = false;
                    if e.is_some() && php::substr(&token.borrow().data, -1, None) == "-" {
                        // perform check whether or not there's a trailing hyphen
                        trailing_hyphen = true;
                    }
                    let data = php::rtrim_chars(&token.borrow().data, "-").to_string();
                    token.borrow_mut().data = data;
                    let mut found_double_hyphen = false;
                    while token.borrow().data.contains("--") {
                        found_double_hyphen = true;
                        let data = token.borrow().data.replace("--", "-");
                        token.borrow_mut().data = data;
                    }
                    let trimmed = php::trim(&token.borrow().data).to_string();
                    if trusted
                        || comment_lookup.get_s(&trimmed).copied().unwrap_or(false)
                        || comment_regexp.as_deref().is_some_and(|re| php::preg_match(re, &trimmed))
                    {
                        // OK good
                        if trailing_hyphen {
                            send(Level::Notice, "Strategy_RemoveForeignElements: Trailing hyphen in comment removed", Vec::new());
                        }
                        if found_double_hyphen {
                            send(Level::Notice, "Strategy_RemoveForeignElements: Hyphens in comment collapsed", Vec::new());
                        }
                    } else {
                        send(Level::Notice, "Strategy_RemoveForeignElements: Comment removed", Vec::new());
                        continue;
                    }
                } else {
                    // strip comments
                    send(Level::Notice, "Strategy_RemoveForeignElements: Comment removed", Vec::new());
                    continue;
                }
            } else if token.borrow().is_text() {
            } else {
                continue;
            }
            result.push(token);
        }
        if let Some(until) = &remove_until {
            send(Level::Error, "Strategy_RemoveForeignElements: Token removed to end", vec![MessageArg::Str(until.clone())]);
        }
        context.current_token.destroy();
        result
    }
}

/// `elseif ($remove_script_contents === false && isset($hidden_elements['script']))`
fn elseif_false(remove_script_contents: &Value, hidden_elements: &mut php::PArray<bool>) {
    if matches!(remove_script_contents, Value::Bool(false)) && hidden_elements.has_s("script") {
        hidden_elements.remove_s("script");
    }
}
