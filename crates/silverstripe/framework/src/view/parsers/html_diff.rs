//! SilverStripe\View\Parsers\HtmlDiff (with sebastian/diff's Differ::diffToArray())

use super::html_value::HtmlValue;
use crate::view::value::raw2xml;

/// Differ::OLD / ADDED / REMOVED
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    /// unchanged (`Differ::OLD`)
    Old,
    /// added (`Differ::ADDED`)
    Added,
    /// removed (`Differ::REMOVED`)
    Removed,
}

/// sebastian/diff (DiffOnlyOutputBuilder): Differ::diffToArray() of two token lists
pub fn diff_to_array(from: &[String], to: &[String]) -> Vec<(String, Edit)> {
    // getArrayDiffParted(): the common start and end
    let mut s = 0;
    while s < from.len() && s < to.len() && from[s] == to[s] {
        s += 1;
    }
    let mut e = 0;
    while e < from.len() - s && e < to.len() - s && from[from.len() - 1 - e] == to[to.len() - 1 - e] {
        e += 1;
    }
    let f = &from[s..from.len() - e];
    let t = &to[s..to.len() - e];
    // selectLcsImplementation(): memory efficient above ~100 MB of matrix
    let common = if 144usize.saturating_mul(f.len().min(t.len()).pow(2)) > 100 * 1024 * 1024 {
        lcs_memory_efficient(f, t)
    } else {
        lcs_time_efficient(f, t)
    };
    let mut diff: Vec<(String, Edit)> = from[..s].iter().map(|v| (v.clone(), Edit::Old)).collect();
    let (mut i, mut j) = (0, 0);
    for token in common {
        while i < f.len() && f[i] != *token {
            diff.push((f[i].clone(), Edit::Removed));
            i += 1;
        }
        while j < t.len() && t[j] != *token {
            diff.push((t[j].clone(), Edit::Added));
            j += 1;
        }
        diff.push((token.clone(), Edit::Old));
        i += 1;
        j += 1;
    }
    diff.extend(f.iter().skip(i).map(|v| (v.clone(), Edit::Removed)));
    diff.extend(t.iter().skip(j).map(|v| (v.clone(), Edit::Added)));
    diff.extend(from[from.len() - e..].iter().map(|v| (v.clone(), Edit::Old)));
    diff
}

/// TimeEfficientLongestCommonSubsequenceCalculator::calculate()
fn lcs_time_efficient<'a>(from: &'a [String], to: &'a [String]) -> Vec<&'a String> {
    let width = from.len() + 1;
    let mut m = vec![0usize; width * (to.len() + 1)];
    for i in 1..=from.len() {
        for j in 1..=to.len() {
            let o = j * width + i;
            let first_or_last = if from[i - 1] == to[j - 1] { m[o - width - 1] + 1 } else { 0 };
            m[o] = first_or_last.max(m[o - 1]).max(m[o - width]);
        }
    }
    let mut common = vec![];
    let (mut i, mut j) = (from.len(), to.len());
    while i > 0 && j > 0 {
        if from[i - 1] == to[j - 1] {
            common.push(&from[i - 1]);
            i -= 1;
            j -= 1;
        } else {
            let o = j * width + i;
            if m[o - width] > m[o - 1] {
                j -= 1;
            } else {
                i -= 1;
            }
        }
    }
    common.reverse();
    common
}

/// MemoryEfficientLongestCommonSubsequenceCalculator::calculate()
fn lcs_memory_efficient<'a>(from: &'a [String], to: &'a [String]) -> Vec<&'a String> {
    if from.is_empty() {
        return vec![];
    }
    if from.len() == 1 {
        return if to.contains(&from[0]) { vec![&from[0]] } else { vec![] };
    }
    let i = from.len() / 2;
    let (from_start, from_end) = from.split_at(i);
    let ll_b = lcs_length(from_start.iter(), to);
    let rev_to: Vec<String> = to.iter().rev().cloned().collect();
    let ll_e = lcs_length(from_end.iter().rev(), &rev_to);
    let (mut j_max, mut max) = (0, 0);
    for j in 0..=to.len() {
        let m = ll_b[j] + ll_e[to.len() - j];
        if m >= max {
            max = m;
            j_max = j;
        }
    }
    let (to_start, to_end) = to.split_at(j_max);
    let mut out = lcs_memory_efficient(from_start, to_start);
    out.extend(lcs_memory_efficient(from_end, to_end));
    out
}

fn lcs_length<'a>(from: impl Iterator<Item = &'a String>, to: &[String]) -> Vec<usize> {
    let mut current = vec![0usize; to.len() + 1];
    for f in from {
        let prev = current.clone();
        for j in 0..to.len() {
            current[j + 1] = if *f == to[j] {
                prev[j] + 1
            } else if current[j] > prev[j + 1] {
                current[j]
            } else {
                prev[j + 1]
            };
        }
    }
    current
}

/// Masterminds\HTML5\Elements: the void HTML5 elements
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "command", "embed", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track", "wbr", "basefont", "bgsound", "frame",
    "isindex",
];
const HTML5_TAGS: &[&str] = &[
    "a", "abbr", "address", "article", "aside", "audio", "b", "bdi", "bdo", "blockquote", "body", "button", "canvas", "caption", "cite", "code", "colgroup", "datalist", "dd", "del",
    "details", "dfn", "dialog", "div", "dl", "dt", "em", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "html",
    "i", "iframe", "kbd", "ins", "label", "legend", "li", "map", "mark", "menu", "meter", "nav", "noscript", "object", "ol", "optgroup", "option", "output", "p", "pre", "progress",
    "q", "rp", "rt", "ruby", "s", "samp", "script", "section", "select", "small", "span", "strong", "style", "sub", "summary", "sup", "table", "tbody", "td", "textarea", "tfoot",
    "th", "thead", "time", "title", "tr", "u", "ul", "var", "video", "noframes", "frameset", "center", "dir", "listing", "plaintext", "applet", "marquee", "xmp", "noembed",
];
const MATHML_TAGS: &[&str] = &[
    "maction", "maligngroup", "malignmark", "math", "menclose", "merror", "mfenced", "mfrac", "mglyph", "mi", "mlabeledtr", "mlongdiv", "mmultiscripts", "mn", "mo", "mover",
    "mpadded", "mphantom", "mroot", "mrow", "ms", "mscarries", "mscarry", "msgroup", "msline", "mspace", "msqrt", "msrow", "mstack", "mstyle", "msub", "msup", "msubsup", "mtable",
    "mtd", "mtext", "mtr", "munder", "munderover",
];
const SVG_TAGS: &[&str] = &[
    "a", "altGlyph", "altGlyphDef", "altGlyphItem", "animate", "animateColor", "animateMotion", "animateTransform", "circle", "clipPath", "color-profile", "cursor", "defs",
    "desc", "ellipse", "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite", "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight",
    "feDropShadow", "feFlood", "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode", "feMorphology", "feOffset", "fePointLight",
    "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence", "filter", "font", "font-face", "font-face-format", "font-face-name", "font-face-src", "font-face-uri",
    "foreignObject", "g", "glyph", "glyphRef", "hkern", "image", "line", "linearGradient", "marker", "mask", "metadata", "missing-glyph", "mpath", "path", "pattern", "polygon",
    "polyline", "radialGradient", "rect", "script", "set", "stop", "style", "svg", "switch", "symbol", "text", "textPath", "title", "tref", "tspan", "use", "view", "vkern",
];

/// HtmlDiff::isOpeningNonVoidTag(): preg_match('/^<(\w*)[ >]/') and a known element that isn't void
fn is_opening_non_void_tag(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('<') else { return false };
    let n = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    if !matches!(rest.as_bytes().get(n), Some(b' ') | Some(b'>')) {
        return false;
    }
    let name = &rest[..n];
    let is_element = HTML5_TAGS.contains(&name.to_ascii_lowercase().as_str())
        || VOID_TAGS.contains(&name.to_ascii_lowercase().as_str())
        || MATHML_TAGS.contains(&name)
        || SVG_TAGS.contains(&name);
    // Elements::isA() looks the name up case-sensitively
    is_element && !VOID_TAGS.contains(&name)
}

/// HtmlDiff::explodeToHtmlChunks() of a string
fn explode_to_html_chunks(content: &str) -> Vec<String> {
    let content = content.replace("&nbsp;", " ").replace('<', " <").replace('>', "> ");
    let mut chunks = vec![];
    let mut current = String::new();
    // preg_split('/[\s]+/'): ASCII whitespace (space, \t, \n, \v, \f, \r)
    for item in content.split(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')) {
        if item.is_empty() {
            continue;
        }
        // If we've started a chunk, keep going until we close the tag.
        if !current.is_empty() {
            current.push(' ');
            current.push_str(item);
            if item.ends_with('>') {
                chunks.push(std::mem::take(&mut current));
            }
            continue;
        }
        // If we open a tag, start a new chunk.
        if item.starts_with('<') && !item.ends_with('>') {
            current = item.to_string();
            continue;
        }
        chunks.push(item.to_string());
    }
    chunks
}

/// HtmlDiff::addToHtmlBlocks()
fn add_to_html_blocks(blocks: &mut Vec<String>, open: &mut i64, look_for_tag: bool, value: &str) {
    let already_mid_block = *open > 0;
    let can_add_tags = look_for_tag || already_mid_block;
    if already_mid_block {
        let last = blocks.last_mut().expect("a block is open");
        last.push(' ');
        last.push_str(value);
    } else {
        blocks.push(value.to_string());
    }
    if can_add_tags && is_opening_non_void_tag(value) {
        *open += 1;
    } else if already_mid_block && value.starts_with("</") {
        *open -= 1;
    }
}

/// HtmlDiff::convertDiffToHtmlBlocks()
fn convert_diff_to_html_blocks(diff: &[(String, Edit)]) -> (Vec<String>, Vec<String>) {
    let (mut old, mut new) = (vec![], vec![]);
    let (mut open_old, mut open_new) = (0, 0);
    for (value, edit) in diff {
        match edit {
            Edit::Old => {
                if value.is_empty() {
                    continue;
                }
                add_to_html_blocks(&mut old, &mut open_old, false, value);
                add_to_html_blocks(&mut new, &mut open_new, false, value);
            }
            Edit::Added => add_to_html_blocks(&mut new, &mut open_new, true, value),
            Edit::Removed => add_to_html_blocks(&mut old, &mut open_old, true, value),
        }
    }
    (old, new)
}

/// HtmlDiff::createFinalDiffBlocks()
fn create_final_diff_blocks(diff: Vec<(String, Edit)>, escaped: bool) -> Vec<(String, Edit)> {
    let mut blocks: Vec<(String, Edit)> = vec![];
    let mut building: Option<Edit> = None;
    let mut open = 0i64;
    for (value, edit) in diff {
        let is_closing_tag = !escaped && value.starts_with("</");
        let is_opening_non_void_tag = !escaped && is_opening_non_void_tag(&value);
        // If we were building a DIFFERENT type of block, or we've run out of open tags and are closing something
        // earlier in the chain, close the previous block and start a new one
        if building != Some(edit) || (is_closing_tag && open <= 0) {
            building = Some(edit);
            open = if is_opening_non_void_tag { 1 } else { 0 };
            blocks.push((value, edit));
            continue;
        }
        if is_opening_non_void_tag {
            open += 1;
        }
        if is_closing_tag {
            open -= 1;
        }
        let last = blocks.last_mut().expect("a block is being built");
        last.0.push(' ');
        last.0.push_str(&value);
    }
    blocks
}

/// HtmlDiff::cleanHTML(): HTMLCleaner::inst() if there is one (neither HTMLPurifier nor tidy is installed),
/// else HTMLValue::getContent()
fn clean_html(content: &str) -> String {
    let cleaned = super::html_cleaner::inst().and_then(|c| c.clean_html(content).ok());
    let content = cleaned.unwrap_or_else(|| HtmlValue::new(content).get_content());
    // Remove empty <ins /> and <del /> tags because browsers hate them: preg_replace('/<(ins|del)[^>]*\/>/', '')
    let mut out = String::with_capacity(content.len());
    let mut rest = content.as_str();
    while let Some(p) = rest.find('<') {
        let after = &rest[p + 1..];
        let tag = if after.starts_with("ins") || after.starts_with("del") { Some(&after[3..]) } else { None };
        if let Some(tail) = tag {
            let end = tail.find('>').unwrap_or(tail.len());
            if end > 0 && tail.as_bytes().get(end) == Some(&b'>') && tail.as_bytes()[end - 1] == b'/' {
                out.push_str(&rest[..p]);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push_str(&rest[..p + 1]);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// HtmlDiff::compareHtml() of two strings
pub fn compare_html(from: &str, to: &str, escape: bool) -> String {
    // Get HTML chunks even if we're going to escape it later
    let from = explode_to_html_chunks(from);
    let to = explode_to_html_chunks(to);
    let mut diff = diff_to_array(&from, &to);
    // If we aren't escaping the HTML, convert the first diff into clean HTML blocks and then run a new diff
    // on the blocks to get an end result that doesn't have broken HTML
    if !escape {
        let (old, new) = convert_diff_to_html_blocks(&diff);
        diff = diff_to_array(&old, &new);
    }
    let diff = create_final_diff_blocks(diff, escape);
    let mut content = String::new();
    for (value, edit) in diff {
        let value = if escape { raw2xml(&value) } else { value };
        match edit {
            Edit::Old => content.push_str(&format!(" {value} ")),
            Edit::Added => content.push_str(&format!(" <ins>{value}</ins> ")),
            Edit::Removed => content.push_str(&format!(" <del>{value}</del> ")),
        }
    }
    clean_html(&content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Vec<String> {
        s.split(' ').filter(|x| !x.is_empty()).map(String::from).collect()
    }

    #[test]
    fn diff_tokens() {
        let d = diff_to_array(&v("a b c d"), &v("a x c d e"));
        let kinds: Vec<_> = d.iter().map(|(t, e)| format!("{t}{}", match e { Edit::Old => "", Edit::Added => "+", Edit::Removed => "-" })).collect();
        assert_eq!(kinds, vec!["a", "b-", "x+", "c", "d", "e+"]);
    }

    /// HD_JSON=<file>: [[from, to, escape, PHP compareHtml()], …]
    #[test]
    fn against_php() {
        let Ok(path) = std::env::var("HD_JSON") else { return };
        let cases: Vec<(String, String, bool, String)> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for (from, to, escape, expected) in cases {
            assert_eq!(compare_html(&from, &to, escape), expected, "{from:?} -> {to:?}");
        }
    }

    #[test]
    fn opening_tags() {
        assert!(is_opening_non_void_tag("<p>"));
        assert!(is_opening_non_void_tag("<a href=\"x\">"));
        assert!(!is_opening_non_void_tag("<br>"));
        assert!(is_opening_non_void_tag("<BR>"));
        assert!(!is_opening_non_void_tag("</p>"));
        assert!(!is_opening_non_void_tag("<foo>"));
    }
}
