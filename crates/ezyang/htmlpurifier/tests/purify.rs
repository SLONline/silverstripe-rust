//! HTMLPurifier::purify() with both lexers; the expected output is what HTML Purifier 4.19.1 gives in PHP
//! (tools/htmlpurifier/purify-php.php). The full comparison is tools/htmlpurifier-compare.sh.

use std::rc::Rc;

use htmlpurifier::php::Value;
use htmlpurifier::{Config, ConfigInput, HTMLPurifier};

fn purify(lexer: &str, directives: &[(&str, Value)], html: &str) -> String {
    let config = Config::create_default();
    config.set("Core.LexerImpl", Value::s(lexer));
    for (k, v) in directives {
        config.set(k, v.clone());
    }
    HTMLPurifier::new(ConfigInput::Config(Rc::new(config))).purify(html, None)
}

/// (directives, input, output with DOMLex, output with DirectLex)
fn cases() -> Vec<(Vec<(&'static str, Value)>, &'static str, &'static str, &'static str)> {
    vec![
        (vec![], "<b>bold</b> <i>it", "<b>bold</b> <i>it</i>", "<b>bold</b> <i>it</i>"),
        (vec![], "<p onclick=\"x()\">a<script>alert(1)</script></p>", "<p>a</p>", "<p>a</p>"),
        (
            vec![],
            "<a href=\"javascript:alert(1)\">x</a><a href=\"http://example.com/\">y</a>",
            "<a>x</a><a href=\"http://example.com/\">y</a>",
            "<a>x</a><a href=\"http://example.com/\">y</a>",
        ),
        (vec![], "<ul><li>one<li>two</ul>", "<ul><li>one</li><li>two</li></ul>", "<ul><li>one</li><li>two</li></ul>"),
        (vec![], "<table><td>no tr</td></table>", "", ""),
        (vec![], "x</div>y<b>z</b>", "xy<b>z</b>", "xy<b>z</b>"),
        (vec![], "a <3 b <!-- c --> &amp; &nbsp;", "a &lt;3 b  &amp; \u{a0}", "a &lt;3 b  &amp; &amp;nbsp;"),
        (vec![("HTML.Allowed", Value::s("p,b"))], "<p><b>x</b><i>y</i></p>", "<p><b>x</b>y</p>", "<p><b>x</b>y</p>"),
        (vec![("AutoFormat.AutoParagraph", Value::Bool(true))], "a\n\nb", "<p>a</p>\n\n<p>b</p>", "<p>a</p>\n\n<p>b</p>"),
        (
            vec![("AutoFormat.Linkify", Value::Bool(true))],
            "see http://example.com/ now",
            "see <a href=\"http://example.com/\">http://example.com/</a> now",
            "see <a href=\"http://example.com/\">http://example.com/</a> now",
        ),
        (
            vec![("CSS.AllowedProperties", Value::s("color"))],
            "<span style=\"color:red;font-size:9px\">c</span>",
            "<span style=\"color:#FF0000;\">c</span>",
            "<span style=\"color:#FF0000;\">c</span>",
        ),
        (
            vec![("Core.EscapeInvalidTags", Value::Bool(true))],
            "<foo>bar</foo>",
            "&lt;foo&gt;bar&lt;/foo&gt;",
            "&lt;foo&gt;bar&lt;/foo&gt;",
        ),
    ]
}

#[test]
fn purify_dom_lex() {
    for (directives, input, dom, _) in cases() {
        assert_eq!(purify("DOMLex", &directives, input), dom, "DOMLex: {input}");
    }
}

#[test]
fn purify_direct_lex() {
    for (directives, input, _, direct) in cases() {
        assert_eq!(purify("DirectLex", &directives, input), direct, "DirectLex: {input}");
    }
}
