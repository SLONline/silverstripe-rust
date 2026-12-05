# symfony/dom-crawler

Classes of `vendor/symfony/dom-crawler` needed by `SilverStripe\Dev\TestSession` (submitForm, lastPage).
`[x]` = ported 1:1 and verified against PHP (symfony/dom-crawler 7.4, PHP 8.5), `[~]` = partly, `[ ]` = missing.
DOMXPath (XPath 1.0) is in `crates/masterminds/html5/src/xpath.rs`.

- [x] `Symfony\Component\DomCrawler\Crawler` → `crates/symfony/dom-crawler/src/crawler.rs` — HTML through the HTML5 algorithm (html5ever as Dom\HTMLDocument + copyFromHtml5ToDom), XML (loadXML), charset from `<meta>`; all methods; CSS methods (filter, matches, closest, children($selector)) return LogicException as PHP does without symfony/css-selector (not installed in the reference PHP). Verified: `tools/dom-crawler/fixture.php` + `tests/compare_php.rs` (0 differences)
- [x] `Symfony\Component\DomCrawler\Form` → `crates/symfony/dom-crawler/src/form.rs` — getPhpValues as pairs for parse_str
- [x] `Symfony\Component\DomCrawler\FormFieldRegistry` → `crates/symfony/dom-crawler/src/form_field_registry.rs`
- [x] `Symfony\Component\DomCrawler\AbstractUriElement` → `crates/symfony/dom-crawler/src/abstract_uri_element.rs`
- [x] `Symfony\Component\DomCrawler\UriResolver` → `crates/symfony/dom-crawler/src/uri_resolver.rs`
- [x] `Symfony\Component\DomCrawler\Field\FormField` → `crates/symfony/dom-crawler/src/field/form_field.rs`
- [x] `Symfony\Component\DomCrawler\Field\ChoiceFormField` → `crates/symfony/dom-crawler/src/field/choice_form_field.rs`
- [x] `Symfony\Component\DomCrawler\Field\InputFormField` → `crates/symfony/dom-crawler/src/field/input_form_field.rs`
- [x] `Symfony\Component\DomCrawler\Field\TextareaFormField` → `crates/symfony/dom-crawler/src/field/textarea_form_field.rs`
- [x] `Symfony\Component\DomCrawler\Field\FileFormField` → `crates/symfony/dom-crawler/src/field/file_form_field.rs`
- [x] `Symfony\Component\DomCrawler\Link` → `crates/symfony/dom-crawler/src/link.rs`
- [x] `Symfony\Component\DomCrawler\Image` → `crates/symfony/dom-crawler/src/image.rs`
