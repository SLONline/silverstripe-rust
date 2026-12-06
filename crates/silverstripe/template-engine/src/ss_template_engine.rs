//! `SilverStripe\TemplateEngine\SSTemplateEngine` – compiles `.ss` templates with SSTemplateParser and
//! executes the node tree in a ScopeManager (the PHP engine runs the compiled PHP code).
//!
//! The compiled templates are kept by the framework's view Engine (PHP: `.cache*` files in TEMP_PATH) and the
//! `<% cached %>` blocks in its partial cache store.

use std::any::Any;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use framework::view::cache::PartialCache;
use framework::view::render::Renderer;
use framework::view::template_engine::TemplateEngine;
use framework::view::value::Value;
use framework::view::{Engine, Template};

use crate::exception::SSTemplateParseException;
use crate::scope_manager::ScopeManager;
use crate::ss_template_parser::{Arg, CacheBlock, CachePart, Lookup, Node, SSTemplateParser};
use crate::template_parser::TemplateParser;

/// silverstripe/template-engine: `.ss` templates
#[derive(Default)]
pub struct SSTemplateEngine {
    /// setParser() / getParser()
    parser: SSTemplateParser,
    /// setPartialCacheStore() (default: the Engine's `CacheInterface.cacheblock`)
    partial_cache_store: Option<Arc<PartialCache>>,
    /// SSViewer.source_file_comments in dev mode: `<!-- template X -->` comments
    source_file_comments: bool,
}

impl TemplateEngine for SSTemplateEngine {
    /// SSTemplateParser::compileString()
    fn compile(&self, path: &Path, src: &str) -> Result<Box<dyn Any + Send + Sync>, String> {
        self.parser
            .compile_string_with(src, &path.display().to_string(), self.source_file_comments)
            .map(|n| Box::new(n) as Box<dyn Any + Send + Sync>)
            .map_err(|e| format!("template parse error in {}: {}", path.display(), e))
    }

    /// SSTemplateEngine::render(): `item` as the top scope plus `overlay` values
    fn render(&self, r: &Renderer, tpl: &Template, item: Value, overlay: HashMap<String, Value>) -> String {
        let s = ScopeManager::new(r, self, item, overlay);
        let mut out = String::with_capacity(8192);
        s.render_nodes(template_nodes(tpl), &mut out);
        out
    }
}

impl SSTemplateEngine {
    /// `__construct()`
    pub fn new() -> Self {
        Self::default()
    }

    /// The engine with SSViewer.source_file_comments (only used when Director::isDev())
    pub fn with_source_file_comments(mut self, on: bool) -> Self {
        self.source_file_comments = on;
        self
    }

    /// execute_template(): render the first of `candidates` found (with `Includes` templates first) on `data`
    pub fn execute_template(r: &Renderer, candidates: &[&str], data: Value, overlay: HashMap<String, Value>) -> String {
        let typed: Vec<(String, Option<&str>)> =
            candidates.iter().map(|c| (c.to_string(), Some("Includes"))).chain(candidates.iter().map(|c| (c.to_string(), None))).collect();
        match r.engine.find_template_typed(&typed, None) {
            Some(tpl) => r.render_template(&tpl, data, overlay),
            None => String::new(),
        }
    }

    /// flush(): the compiled templates and the partial cache
    pub fn flush(engine: &Engine) {
        Self::flush_template_cache(engine, true);
        Self::flush_cache_block_cache(engine, true);
    }

    /// flushTemplateCache(): drop the compiled templates (PHP deletes TEMP_PATH/.cache*)
    pub fn flush_template_cache(engine: &Engine, _force: bool) {
        engine.flush_template_cache();
    }

    /// flushCacheBlockCache(): clear the partial cache of `<% cached %>` blocks
    pub fn flush_cache_block_cache(engine: &Engine, _force: bool) {
        engine.partial_cache.clear();
    }

    /// hasTemplate()
    pub fn has_template(&self, engine: &Engine, candidates: &[&str]) -> bool {
        engine.find_template(candidates, None).is_some()
    }

    /// renderString(): compile and render template source (PHP caches the compiled code in TEMP_PATH under sha1
    /// of the source; here it is compiled per call)
    pub fn render_string(&self, r: &Renderer, template: &str, model: Value, overlay: HashMap<String, Value>) -> Result<String, SSTemplateParseException> {
        let hash = sha1_hex(template);
        let nodes = self.parser.compile_string(template, &format!("string sha1={hash}"))?;
        let tpl = Template { path: Default::default(), compiled: Box::new(nodes) };
        Ok(TemplateEngine::render(self, r, &tpl, model, overlay))
    }

    /// render() of the first template of `candidates` (setTemplate()); `Err` is PHP's MissingTemplateException
    pub fn render_template(&self, r: &Renderer, candidates: &[&str], model: Value, overlay: HashMap<String, Value>) -> Result<String, String> {
        if candidates.is_empty() {
            return Err("No template to render. Try calling setTemplate() or passing template candidates into the constructor.".into());
        }
        match r.engine.find_template(candidates, None) {
            Some(tpl) => Ok(TemplateEngine::render(self, r, &tpl, model, overlay)),
            None => Err(format!("None of the following templates could be found: {candidates:?}")),
        }
    }

    /// setParser()
    pub fn set_parser(&mut self, parser: SSTemplateParser) -> &mut Self {
        self.parser = parser;
        self
    }

    /// getParser()
    pub fn get_parser(&self) -> &SSTemplateParser {
        &self.parser
    }

    /// The parser to add blocks to
    pub fn parser_mut(&mut self) -> &mut SSTemplateParser {
        &mut self.parser
    }

    /// setPartialCacheStore()
    pub fn set_partial_cache_store(&mut self, cache: Arc<PartialCache>) -> &mut Self {
        self.partial_cache_store = Some(cache);
        self
    }

    /// getPartialCacheStore()
    pub fn get_partial_cache_store<'e>(&'e self, engine: &'e Engine) -> &'e PartialCache {
        self.partial_cache_store.as_deref().unwrap_or(&engine.partial_cache)
    }
}

/// The parsed nodes of a template compiled by this engine
fn template_nodes(tpl: &Template) -> &[Node] {
    tpl.compiled.downcast_ref::<Vec<Node>>().map(|v| v.as_slice()).unwrap_or(&[])
}

impl ScopeManager<'_, '_> {
    pub(crate) fn render_nodes(&self, nodes: &[Node], out: &mut String) {
        for n in nodes {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Lookup(lk) => out.push_str(&self.get_output_value(lk)),
                Node::If(branches, else_nodes) => {
                    match branches.iter().find(|(cond, _)| self.eval_expr(cond)) {
                        Some((_, body)) => self.render_nodes(body, out),
                        None => {
                            if let Some(e) = else_nodes {
                                self.render_nodes(e, out);
                            }
                        }
                    }
                }
                Node::Loop(lk, body) => {
                    let v = match lk {
                        Some(lk) => self.eval_lookup(lk),
                        None => self.self_(),
                    };
                    let items = self.next_items(&v, lk.is_some());
                    let total = items.len();
                    for (idx, it) in items.into_iter().enumerate() {
                        self.push_scope(it, Some((idx, total)));
                        self.render_nodes(body, out);
                        self.pop_scope();
                    }
                }
                // ClosedBlock_Handle_With(): the body is rendered in the new scope even without a value
                Node::With(lk, body) => {
                    let v = self.eval_lookup(lk);
                    self.push_scope(v, None);
                    self.render_nodes(body, out);
                    self.pop_scope();
                }
                Node::Block(body) => self.render_nodes(body, out),
                Node::Include(name, args) => {
                    if let Some(tpl) = self.r.engine.find_include(name) {
                        let mut ov = HashMap::new();
                        for (k, a) in args {
                            ov.insert(k.clone(), self.eval_arg(a));
                        }
                        let item = self.current_item();
                        // includes run in a new scope on the current item
                        let saved = std::mem::take(&mut *self.frames.borrow_mut());
                        let iter = saved.last().and_then(|f| f.iter);
                        self.push_scope(item, iter);
                        let mut merged: HashMap<String, Value> = HashMap::new();
                        if let Some(top) = self.overlay.borrow().last() {
                            for (k, v) in top.iter() {
                                merged.insert(k.clone(), v.clone());
                            }
                        }
                        merged.extend(ov);
                        self.overlay.borrow_mut().push(std::rc::Rc::new(merged));
                        self.render_nodes(template_nodes(&tpl), out);
                        self.overlay.borrow_mut().pop();
                        *self.frames.borrow_mut() = saved;
                    }
                }
                Node::Require(kind, args) => {
                    let args: Vec<String> = args.iter().map(|a| self.eval_arg(a).raw(self.r)).collect();
                    self.r.engine.require(kind, &args, &mut self.r.requirements.borrow_mut());
                }
                // OpenBlock_Handle_Base_tag(): SSViewer::getBaseTag() in the XHTML form after an XHTML doctype
                Node::BaseTag => {
                    let xhtml = regex::Regex::new(r"(?i)<!DOCTYPE[^>]+xhtml").unwrap().is_match(out);
                    let base = format!("{}/", self.r.req.absolute_base_url().trim_end_matches('/'));
                    out.push_str(&if xhtml { format!("<base href=\"{base}\" />") } else { format!("<base href=\"{base}\">") });
                }
                // OpenBlock_Handle_Current_page(): `$_SERVER[SCRIPT_URL]` (an undefined constant in PHP 8)
                Node::CurrentPage => {}
                Node::Translate { key, default, args } => {
                    // injection values are passed as getOutputValue() (escaped output)
                    let inj: Vec<(&str, String)> = args.iter().map(|(name, a)| (name.as_str(), self.arg_output(a))).collect();
                    out.push_str(&self.r.engine.t(key, default, &inj));
                }
                Node::Cached(block) => self.render_cached(block, out),
                Node::Custom { handler, args, body } => {
                    let render_body = || {
                        let mut s = String::new();
                        if let Some(b) = body {
                            self.render_nodes(b, &mut s);
                        }
                        s
                    };
                    let b: Option<&dyn Fn() -> String> = if body.is_some() { Some(&render_body) } else { None };
                    out.push_str(&handler.0.render(self, args, b));
                }
            }
        }
    }

    /// CacheBlock: every template part is cached under
    /// sha1(global key) _ sha1(part) [_ sha1(passed key)] _ index, unless the condition fails.
    fn render_cached(&self, block: &CacheBlock, out: &mut String) {
        let use_cache = match &block.cond {
            Some((is_if, e)) => self.eval_expr(e) == *is_if,
            None => true,
        };
        let cache = self.engine.get_partial_cache_store(self.r.engine);
        for part in &block.parts {
            match part {
                CachePart::Nested(n) => self.render_nodes(std::slice::from_ref(n), out),
                CachePart::Template(nodes, hash, index) => {
                    if !use_cache {
                        self.render_nodes(nodes, out);
                        continue;
                    }
                    let key = self.cache_key(block, hash, *index);
                    if let Some(v) = cache.get(&key) {
                        out.push_str(&v);
                        continue;
                    }
                    let mut val = String::new();
                    self.render_nodes(nodes, &mut val);
                    out.push_str(&val);
                    cache.set(key, val);
                }
            }
        }
    }

    fn cache_key(&self, block: &CacheBlock, hash: &str, index: usize) -> String {
        // SSTemplateEngine.global_key: '$CurrentReadingMode, $CurrentUser.ID'
        let global = format!(
            "{}, {}",
            self.get_output_value(&simple_lookup(&["currentreadingmode"])),
            self.get_output_value(&simple_lookup(&["currentuser", "id"]))
        );
        let mut key = format!("{}_{}", sha1_hex(&global), hash);
        if !block.args.is_empty() {
            let passed: Vec<String> = block
                .args
                .iter()
                .map(|a| match a {
                    Arg::Str(s) => s.clone(),
                    a => self.arg_output(a),
                })
                .collect();
            key.push('_');
            key.push_str(&sha1_hex(&passed.join("_")));
        }
        format!("{key}_{index}")
    }
}

fn simple_lookup(names: &[&str]) -> Lookup {
    Lookup { steps: names.iter().map(|n| crate::ss_template_parser::Step { name: n.to_ascii_lowercase(), orig: n.to_string(), args: None }).collect() }
}

fn sha1_hex(s: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}
