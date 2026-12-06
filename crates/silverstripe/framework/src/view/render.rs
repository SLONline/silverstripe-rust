//! SSViewer render context: the request, globals, Requirements and the lazy underlay shared by all
//! templates rendered for one response. The templates themselves are evaluated by the
//! `TemplateEngine` (silverstripe/template-engine).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::value::Value;
use super::{Engine, Template};
use crate::control::RequestContext;
use crate::view::requirements::Requirements;

/// Global template providers (TemplateGlobalProvider implementations).
pub trait Globals {
    /// The value of global `name` (lowercase) called with `args`; None if no provider has it.
    fn global(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value>;
}

/// Per-request render state (requirements, request info, globals).
pub struct Renderer<'a> {
    /// the shared SSViewer configuration
    pub engine: &'a Engine,
    /// the request being rendered for
    pub req: &'a RequestContext,
    /// the template global providers
    pub globals: &'a dyn Globals,
    /// Requirements::backend() of this render (shared with the Requirements facade while it is current)
    pub requirements: Rc<RefCell<Requirements>>,
    /// Lazy-evaluated underlay of the top-level template (`$Layout`, `$Content`)
    pub underlay: RefCell<HashMap<String, Rc<dyn Fn(&Renderer) -> Value + 'a>>>,
    /// An exception thrown while rendering (PHP aborts the render with it), as `Class: message`: the first one
    /// is kept, and whoever started the render reports it instead of the output (see `throw` / `take_exception`)
    pub exception: RefCell<Option<String>>,
    /// registers the engine and request of this render as the current ones (see `with_current`)
    _current: CurrentGuard,
}

/// The engine and request of the live renders of this thread, innermost last (PHP: SSViewer / i18n state and
/// Director's current request, read by code without a Renderer such as HTMLEditorConfig::getAttributes()).
/// An entry points to the `&'a Engine` / `&'a RequestContext` of a `Renderer<'a>` and is removed when that
/// Renderer is dropped, so the pointers are valid while the entry exists.
type CurrentEntry = (u64, *const Engine, *const RequestContext, Rc<RefCell<Requirements>>);

thread_local! {
    static CURRENT: RefCell<Vec<CurrentEntry>> = const { RefCell::new(Vec::new()) };
    /// the exception a render threw that nobody caught (`Class: message`); the request ends with the error
    /// handler's response (see `take_uncaught_exception`)
    static UNCAUGHT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The exception a render of this thread threw and no caller took (Renderer::take_exception), if any; clears
/// it. The web request takes it at its end: PHP's uncaught exception reaches the error handler.
pub fn take_uncaught_exception() -> Option<String> {
    UNCAUGHT.with(|u| u.borrow_mut().take())
}

struct CurrentGuard(u64);

impl CurrentGuard {
    fn push(engine: &Engine, req: &RequestContext, requirements: Rc<RefCell<Requirements>>) -> CurrentGuard {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        CURRENT.with(|c| c.borrow_mut().push((id, engine as *const Engine, req as *const RequestContext, requirements)));
        CurrentGuard(id)
    }
}

impl Drop for CurrentGuard {
    fn drop(&mut self) {
        let id = self.0;
        let _ = CURRENT.try_with(|c| c.borrow_mut().retain(|e| e.0 != id));
    }
}

/// Requirements::backend(): the requirements of the innermost live Renderer of this thread
pub fn current_requirements() -> Option<Rc<RefCell<Requirements>>> {
    CURRENT.with(|c| c.borrow().last().map(|e| e.3.clone()))
}

/// `f` with the engine and request of the innermost live Renderer of this thread (None without one)
pub fn with_current<R>(f: impl FnOnce(&Engine, &RequestContext) -> R) -> Option<R> {
    let entry = CURRENT.with(|c| c.borrow().last().map(|e| (e.0, e.1, e.2)))?;
    // SAFETY: the entry is removed when its Renderer is dropped; until then the Renderer borrows both for 'a
    let (engine, req) = unsafe { (&*entry.1, &*entry.2) };
    Some(f(engine, req))
}

impl<'a> Renderer<'a> {
    /// A renderer with empty requirements, registered as the current one of this thread until it is dropped.
    pub fn new(engine: &'a Engine, req: &'a RequestContext, globals: &'a dyn Globals) -> Self {
        let requirements = Rc::new(RefCell::new(Requirements::default()));
        Renderer {
            engine,
            req,
            globals,
            requirements: requirements.clone(),
            underlay: RefCell::new(HashMap::new()),
            exception: RefCell::new(None),
            _current: CurrentGuard::push(engine, req, requirements),
        }
    }

    /// throw $e during the render: `class` is the exception's class, `message` its getMessage()
    pub fn throw(&self, class: &str, message: &str) {
        let mut e = self.exception.borrow_mut();
        if e.is_none() {
            let thrown = format!("{class}: {message}");
            UNCAUGHT.with(|u| {
                u.borrow_mut().get_or_insert_with(|| thrown.clone());
            });
            *e = Some(thrown);
        }
    }

    /// The exception the render threw (`Class: message`), if any; clears it
    pub fn take_exception(&self) -> Option<String> {
        let e = self.exception.borrow_mut().take();
        if e.is_some() {
            UNCAUGHT.with(|u| *u.borrow_mut() = None);
        }
        e
    }

    /// Render a parsed template with `item` as the top scope and `overlay` values
    /// (SSViewer::process without the post-processing).
    pub fn render_template(&self, tpl: &Template, item: Value, overlay: HashMap<String, Value>) -> String {
        self.engine.template_engine.render(self, tpl, item, overlay)
    }

    /// SSViewer::process – render + Requirements::includeInHTML + rewriteHashLinks (getRewriteHashLinksDefault())
    pub fn process(&self, tpl: &Template, item: Value, overlay: HashMap<String, Value>) -> String {
        let out = self.render_template(tpl, item, overlay);
        let out = self.requirements.borrow_mut().include_in_html(out);
        match super::ss_viewer::get_rewrite_hash_links_default() {
            Some(r @ (super::ss_viewer::RewriteHashLinks::On | super::ss_viewer::RewriteHashLinks::Php)) => {
                super::ss_viewer::rewrite_hash_links(out, self.req, r == super::ss_viewer::RewriteHashLinks::Php)
            }
            _ => out,
        }
    }
}
