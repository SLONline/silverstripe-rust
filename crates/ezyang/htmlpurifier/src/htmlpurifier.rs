//! `HTMLPurifier`: facade that coordinates HTML Purifier's subsystems in order to purify HTML.
//!
//! HTML Purifier is an HTML filter that will take an arbitrary snippet of HTML and rigorously test,
//! validate and filter it into a version that is safe for output onto webpages. It achieves this by:
//!
//!  -# Lexing (parsing into tokens) the document,
//!  -# Executing various strategies on the tokens:
//!      -# Removing all elements not in the whitelist,
//!      -# Making the tokens well-formed,
//!      -# Fixing the nesting of the nodes, and
//!      -# Validating attributes of the nodes; and
//!  -# Generating HTML from the purified tokens.
//!
//! However, most users will only need to interface with the HTMLPurifier and HTMLPurifier_Config.

use std::cell::RefCell;
use std::rc::Rc;

use crate::config::{Config, ConfigInput};
use crate::context::Context;
use crate::encoder::Encoder;
use crate::error_collector::ErrorCollector;
use crate::filter::{self, FilterRef};
use crate::generator::Generator;
use crate::id_accumulator::IDAccumulator;
use crate::language_factory::LanguageFactory;
use crate::lexer;
use crate::php::{self, Level, Value};
use crate::strategy::core::Core;
use crate::strategy::Strategy;

/// Version of HTML Purifier.
pub const VERSION: &str = "4.19.1";

/// `HTMLPurifier`
pub struct HTMLPurifier {
    /// Version of HTML Purifier.
    pub version: &'static str,
    /// Global configuration object.
    pub config: Rc<Config>,
    /// Array of extra filter objects to run on HTML, for backwards compatibility.
    filters: Vec<FilterRef>,
    /// Strategy (Core) used to purify the tokens.
    strategy: Core,
    /// Generator of the last purify() call.
    generator: Option<Rc<Generator>>,
    /// Resultant context of last run purification.
    pub context: Option<Rc<Context>>,
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<RefCell<HTMLPurifier>>>> = const { RefCell::new(None) };
}

impl HTMLPurifier {
    /// Initializes the purifier.
    pub fn new(config: ConfigInput) -> Self {
        HTMLPurifier {
            version: VERSION,
            config: Config::create(config, None),
            filters: Vec::new(),
            strategy: Core::new(),
            generator: None,
            context: None,
        }
    }

    /// Adds a filter to process the output. First come first serve
    #[deprecated(note = "use configuration directives in the Filter namespace or Filter.Custom")]
    pub fn add_filter(&mut self, filter: FilterRef) {
        php::trigger_error(
            "HTMLPurifier->addFilter() is deprecated, use configuration directives in the Filter namespace or Filter.Custom",
            Level::UserWarning,
        );
        self.filters.push(filter);
    }

    /// Filters an HTML snippet/document to be XSS-free and standards-compliant.
    pub fn purify(&mut self, html: &str, config: Option<ConfigInput>) -> String {
        let out = self.purify_bytes(html.as_bytes(), config);
        String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    }

    /// [`purify`](Self::purify) over raw bytes in %Core.Encoding
    pub fn purify_bytes(&mut self, html: &[u8], config: Option<ConfigInput>) -> Vec<u8> {
        // :TODO: make the config merge in, instead of replace
        let config = match config {
            Some(ConfigInput::Default) | None => self.config.clone(),
            Some(c) => Config::create(c, None),
        };

        // implementation is partially environment dependant, partially
        // configuration dependant
        let lexer = lexer::create(&config);

        let context = Rc::new(Context::new());

        // setup HTML generator
        let generator = Rc::new(Generator::new(&config, &context));
        self.generator = Some(generator.clone());
        context.generator.register(generator.clone());

        // set up global context variables
        if config.get_bool("Core.CollectErrors") {
            // may get moved out if other facilities use it
            let language_factory = LanguageFactory::instance();
            let language = language_factory.create(&config, &context, None);
            context.locale.register(Rc::new(language));

            let error_collector = ErrorCollector::new(&context);
            context.error_collector.register(Rc::new(RefCell::new(error_collector)));
        }

        // setup id_accumulator context, necessary due to the fact that
        // AttrValidator can be called from many places
        let id_accumulator = IDAccumulator::build(&config, &context);
        context.id_accumulator.register(Rc::new(RefCell::new(id_accumulator)));

        // convert to UTF-8 (invalid UTF-8 is cleaned up front: PHP drops it in the lexer's
        // normalization, which every step before it leaves alone)
        let mut html = if config.get_str("Core.Encoding") == "utf-8" {
            Encoder::clean_utf8_bytes(html)
        } else {
            Encoder::convert_to_utf8(html, &config, &context)
        };

        // setup filters
        let mut filter_flags = config.get_batch("Filter").unwrap_or_default();
        let custom_filters = filter_flags.remove_s("Custom").unwrap_or(Value::Null);
        let mut filters: Vec<FilterRef> = Vec::new();
        for (filter, flag) in filter_flags.iter() {
            if !flag.truthy() {
                continue;
            }
            let filter = filter.as_string();
            if filter.contains('.') {
                continue;
            }
            filters.push(filter::create(&filter));
        }
        if let Value::Arr(custom) = &custom_filters {
            for (_, f) in custom.iter() {
                // maybe "HTMLPurifier_Filter_$filter", but be consistent with AutoFormat
                if let Value::Obj(o) = f {
                    if let Some(f) = o.0.downcast_ref::<FilterRef>() {
                        filters.push(f.clone());
                    }
                }
            }
        }
        filters.extend(self.filters.iter().cloned());
        // maybe prepare(), but later

        for f in &filters {
            html = f.pre_filter(html, &config, &context);
        }

        // purified HTML
        let tokens = lexer.tokenize_html(&html, &config, &context);
        let tokens = self.strategy.execute(tokens, &config, &context);
        html = generator.generate_from_tokens(&tokens);

        for f in filters.iter().rev() {
            html = f.post_filter(html, &config, &context);
        }

        let out = Encoder::convert_from_utf8(&html, &config, &context);
        self.context = Some(context);
        out
    }

    /// Filters an array of HTML snippets
    pub fn purify_array(&mut self, array_of_html: &[String], config: Option<ConfigInput>) -> Vec<String> {
        let mut array = Vec::new();
        let mut last = None;
        for value in array_of_html {
            array.push(self.purify(value, config.clone()));
            last = self.context.clone();
        }
        self.context = last;
        array
    }

    /// Singleton for enforcing just one HTML Purifier in your system
    pub fn instance(prototype: Option<ConfigInput>) -> Rc<RefCell<HTMLPurifier>> {
        INSTANCE.with(|i| {
            let mut i = i.borrow_mut();
            let has_proto = !matches!(prototype, None | Some(ConfigInput::Default));
            if i.is_none() || has_proto {
                *i = Some(Rc::new(RefCell::new(match prototype {
                    Some(p) if has_proto => HTMLPurifier::new(p),
                    _ => HTMLPurifier::new(ConfigInput::Default),
                })));
            }
            i.clone().unwrap()
        })
    }

    /// Singleton for enforcing just one HTML Purifier in your system
    ///
    /// Note: Backwards compatibility, see instance()
    pub fn get_instance(prototype: Option<ConfigInput>) -> Rc<RefCell<HTMLPurifier>> {
        Self::instance(prototype)
    }
}
