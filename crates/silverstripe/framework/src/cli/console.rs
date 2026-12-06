//! The parts of symfony/console that Sake (a Symfony Application) uses: input options and argv
//! binding (ArgvInput + Sake's LegacyParamArgvInput), command lookup with abbreviations and
//! alternatives (Application::find()), the text descriptor (`list`, `help`) and the error block
//! (Application::renderThrowable()). Not SilverStripe classes, so they share one file.

use crate::poly_execution::poly_output::{terminal_width, Format, PolyOutput, Verbosity};

/// InputOption::VALUE_*
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionMode {
    /// `InputOption::VALUE_NONE`: a flag without a value.
    None,
    /// `InputOption::VALUE_REQUIRED`: the option needs a value.
    Required,
    /// `InputOption::VALUE_OPTIONAL`: the value may be omitted.
    Optional,
    /// `InputOption::VALUE_NEGATABLE`: a flag that also accepts `--no-<name>`.
    Negatable,
}

/// Symfony `InputOption`: a command-line option definition.
#[derive(Clone, Debug)]
pub struct InputOption {
    /// Option name without the leading `--`.
    pub name: &'static str,
    /// Shortcut(s) without the leading `-`, several separated by `|`.
    pub shortcut: Option<&'static str>,
    /// Whether and how the option takes a value.
    pub mode: OptionMode,
    /// Description shown in help.
    pub description: String,
    /// Default value, if any.
    pub default: Option<String>,
    /// InputOption::VALUE_IS_ARRAY
    pub is_array: bool,
}

impl InputOption {
    /// `new InputOption($name, $shortcut, $mode, $description)` with no default and not an array.
    pub fn new(name: &'static str, shortcut: Option<&'static str>, mode: OptionMode, description: &str) -> Self {
        InputOption { name, shortcut, mode, description: description.to_string(), default: None, is_array: false }
    }

    /// Builder: marks the option as `VALUE_IS_ARRAY`.
    pub fn with_array(mut self) -> Self {
        self.is_array = true;
        self
    }

    /// `InputOption::isValueRequired()`
    pub fn is_value_required(&self) -> bool {
        self.mode == OptionMode::Required
    }

    /// Builder: sets the default value.
    pub fn with_default(mut self, default: &str) -> Self {
        self.default = Some(default.to_string());
        self
    }

    /// `InputOption::acceptValue()`: true for required or optional values.
    pub fn accept_value(&self) -> bool {
        matches!(self.mode, OptionMode::Required | OptionMode::Optional)
    }
}

/// Symfony `InputArgument`: a positional argument definition.
#[derive(Clone, Debug)]
pub struct InputArgument {
    /// InputArgument::IS_ARRAY
    pub is_array: bool,
    /// Argument name.
    pub name: &'static str,
    /// `InputArgument::REQUIRED`
    pub required: bool,
    /// Description shown in help.
    pub description: &'static str,
    /// Default value, if any.
    pub default: Option<&'static str>,
}

/// Application::getDefaultInputDefinition() + Sake::getDefaultInputDefinition() options
pub fn application_options() -> Vec<InputOption> {
    vec![
        InputOption::new(
            "help",
            Some("h"),
            OptionMode::None,
            "Display help for the given command. When no command is given display help for the <info>list</info> command",
        ),
        InputOption::new("silent", None, OptionMode::None, "Do not output any message"),
        InputOption::new("quiet", Some("q"), OptionMode::None, "Only errors are displayed. All other output is suppressed"),
        InputOption::new(
            "verbose",
            Some("v|vv|vvv"),
            OptionMode::None,
            "Increase the verbosity of messages: 1 for normal output, 2 for more verbose output and 3 for debug",
        ),
        InputOption::new("version", Some("V"), OptionMode::None, "Display this application version"),
        InputOption::new("ansi", None, OptionMode::Negatable, "Force (or disable --no-ansi) ANSI output"),
        InputOption::new("no-interaction", Some("n"), OptionMode::None, "Do not ask any interactive question"),
        InputOption::new("no-database", None, OptionMode::None, "Run the command without connecting to the database"),
        InputOption::new("flush", Some("f"), OptionMode::None, "Flush the cache before running the command"),
    ]
}

/// The bound input of a command (Symfony InputInterface)
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// `--name` / `--name=value` options (negated options as `no-name`)
    pub options: Vec<(String, Option<String>)>,
    /// Positional arguments, in order.
    pub arguments: Vec<String>,
}

impl Input {
    /// Loose parse without a definition (`--name[=value]` options, the rest arguments)
    pub fn parse(args: &[String]) -> Input {
        let mut input = Input::default();
        for a in args {
            if let Some(o) = a.strip_prefix("--") {
                match o.split_once('=') {
                    Some((k, v)) => input.options.push((k.to_string(), Some(v.to_string()))),
                    None => input.options.push((o.to_string(), None)),
                }
            } else {
                input.arguments.push(a.clone());
            }
        }
        input
    }

    /// getOption() as a flag
    pub fn get_option(&self, name: &str) -> bool {
        self.options.iter().any(|(k, v)| k == name && v.as_deref() != Some("0") && v.as_deref() != Some(""))
    }

    /// getOption() of a value option
    pub fn get_option_value(&self, name: &str) -> Option<String> {
        self.options.iter().rev().find(|(k, _)| k == name).and_then(|(_, v)| v.clone())
    }

    /// ArgvInput::bind(): options and arguments against a definition. `tokens` are the tokens
    /// after the application name, the first argument being the command name (the application's
    /// `command` argument); legacy `name=value` parameters of known options become `--name=value`
    /// (LegacyParamArgvInput::bind()).
    pub fn bind(tokens: &[String], options: &[InputOption], arguments: &[InputArgument]) -> Result<Input, String> {
        let mut input = Input::default();
        // LegacyParamArgvInput: `flush=1` style parameters of defined options
        let mut toks: Vec<String> = vec![];
        for t in tokens {
            if !t.starts_with('-') {
                if let Some((k, v)) = t.split_once('=') {
                    if let Some(o) = options.iter().find(|o| o.name == k) {
                        let truthy = !matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no" | "");
                        match o.mode {
                            OptionMode::Required | OptionMode::Optional => {
                                toks.push(if v.is_empty() { format!("--{k}") } else { format!("--{k}={v}") })
                            }
                            OptionMode::Negatable => toks.push(if truthy { format!("--{k}") } else { format!("--no-{k}") }),
                            OptionMode::None => {
                                if truthy || v.is_empty() {
                                    toks.push(format!("--{k}"))
                                }
                            }
                        }
                        continue;
                    }
                }
            }
            toks.push(t.clone());
        }
        let mut only_args = false;
        let mut i = 0;
        let mut positional: Vec<String> = vec![];
        let push_arg = |positional: &mut Vec<String>, t: &str| -> Result<(), String> {
            // the first argument is the command name
            // an array argument (the last one) takes every remaining token
            if positional.len() > arguments.len() && !arguments.last().is_some_and(|a| a.is_array) {
                let command = positional.first().cloned().unwrap_or_default();
                let names: Vec<&str> = arguments.iter().map(|a| a.name).collect();
                return Err(if !names.is_empty() {
                    format!("Too many arguments to \"{command}\" command, expected arguments \"{}\".", names.join("\" \""))
                } else {
                    format!("No arguments expected for \"{command}\" command, got \"{t}\".")
                });
            }
            positional.push(t.to_string());
            Ok(())
        };
        while i < toks.len() {
            let t = toks[i].clone();
            i += 1;
            if only_args {
                push_arg(&mut positional, &t)?;
            } else if t == "--" {
                only_args = true;
            } else if let Some(o) = t.strip_prefix("--") {
                let (name, value) = match o.split_once('=') {
                    Some((k, v)) => (k.to_string(), Some(v.to_string())),
                    None => (o.to_string(), None),
                };
                let opt = options.iter().find(|x| x.name == name);
                let negated = name.strip_prefix("no-").and_then(|n| options.iter().find(|x| x.name == n && x.mode == OptionMode::Negatable));
                match (opt, negated) {
                    (Some(opt), _) => {
                        let mut value = value;
                        if value.is_none() && opt.mode == OptionMode::Required {
                            if let Some(next) = toks.get(i) {
                                if !next.starts_with('-') || next == "-" {
                                    value = Some(next.clone());
                                    i += 1;
                                }
                            }
                            if value.is_none() {
                                return Err(format!("The \"--{name}\" option requires a value."));
                            }
                        }
                        if value.is_some() && !opt.accept_value() {
                            return Err(format!("The \"--{name}\" option does not accept a value."));
                        }
                        input.options.push((name, value));
                    }
                    (None, Some(_)) => input.options.push((name, None)),
                    (None, None) => return Err(format!("The \"--{name}\" option does not exist.")),
                }
            } else if t.len() > 1 && t.starts_with('-') {
                // short options: -q, -vvv, -qn
                let s = &t[1..];
                if s.starts_with("vv") && s.chars().all(|c| c == 'v') {
                    input.options.push(("verbose".into(), None));
                    continue;
                }
                let chars: Vec<char> = s.chars().collect();
                let mut j = 0;
                while j < chars.len() {
                    let c = chars[j].to_string();
                    let opt = options.iter().find(|o| o.shortcut.map(|sc| sc.split('|').any(|x| x == c)).unwrap_or(false));
                    let Some(opt) = opt else {
                        return Err(format!("The \"-{c}\" option does not exist."));
                    };
                    if opt.accept_value() {
                        let rest: String = chars[j + 1..].iter().collect();
                        let rest = rest.strip_prefix('=').map(|r| r.to_string()).unwrap_or(rest);
                        if rest.is_empty() && opt.mode == OptionMode::Required {
                            let v = toks.get(i).cloned();
                            i += 1;
                            input.options.push((opt.name.to_string(), v));
                        } else {
                            input.options.push((opt.name.to_string(), (!rest.is_empty()).then_some(rest)));
                        }
                        break;
                    }
                    input.options.push((opt.name.to_string(), None));
                    j += 1;
                }
            } else {
                push_arg(&mut positional, &t)?;
            }
        }
        // without the command name
        input.arguments = positional.into_iter().skip(1).collect();
        Ok(input)
    }

    /// getArgument() of the command's n-th argument
    pub fn argument(&self, n: usize) -> Option<&str> {
        self.arguments.get(n).map(|s| s.as_str())
    }
}

/// ArgvInput::hasParameterOption() over the raw tokens (before `--`)
pub fn has_parameter_option(tokens: &[String], values: &[&str]) -> bool {
    for t in tokens {
        if t == "--" {
            return false;
        }
        for v in values {
            let leading = if v.starts_with("--") { format!("{v}=") } else { v.to_string() };
            if t == v || (!leading.is_empty() && t.starts_with(&leading)) {
                return true;
            }
            // -qv style combined short options
            if !v.starts_with("--") && v.starts_with('-') && t.starts_with('-') && !t.starts_with("--") && t[1..].contains(&v[1..]) {
                return true;
            }
        }
    }
    false
}

/// ArgvInput::getFirstArgument(): the first token that is not an option (nor an option's value)
pub fn first_argument(tokens: &[String], options: &[InputOption]) -> Option<String> {
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        i += 1;
        if t == "--" {
            return tokens.get(i).cloned();
        }
        if let Some(o) = t.strip_prefix("--") {
            if !o.contains('=') {
                if let Some(opt) = options.iter().find(|x| x.name == o) {
                    if opt.mode == OptionMode::Required {
                        i += 1;
                    }
                }
            }
            continue;
        }
        if t.starts_with('-') && t.len() > 1 {
            continue;
        }
        return Some(t.clone());
    }
    None
}

/// A command as the console application sees it (Symfony Command)
pub struct ConsoleCommand {
    /// Command name, possibly namespaced (`namespace:name`).
    pub name: String,
    /// Alternative names of the command.
    pub aliases: Vec<String>,
    /// One-line description shown in lists.
    pub description: String,
    /// Help text (may contain `%command.name%` placeholders and style tags).
    pub help: String,
    /// Hidden from `list` output.
    pub hidden: bool,
    /// Options defined by the command itself (without the application options).
    pub options: Vec<InputOption>,
    /// Positional arguments of the command.
    pub arguments: Vec<InputArgument>,
    /// comes from a command loader (its aliases are not keys of Application::all() until loaded)
    pub lazy: bool,
}

impl ConsoleCommand {
    /// Command::getSynopsis(true)
    pub fn short_synopsis(&self) -> String {
        let mut elements: Vec<String> = vec![];
        if !self.options.is_empty() {
            elements.push("[options]".into());
        }
        if !elements.is_empty() && !self.arguments.is_empty() {
            elements.push("[--]".into());
        }
        let mut tail = String::new();
        for a in &self.arguments {
            let mut e = format!("<{}>{}", a.name, if a.is_array { "..." } else { "" });
            if !a.required {
                e = format!("[{e}");
                tail.push(']');
            }
            elements.push(e);
        }
        let mut s = elements.join(" ");
        s.push_str(&tail);
        format!("{} {}", self.name, s).trim().to_string()
    }

    /// Command::getSynopsis(false): every option, then the arguments
    pub fn long_synopsis(&self) -> String {
        let mut elements: Vec<String> = vec![];
        for o in &self.options {
            let value = if o.accept_value() {
                let (l, r) = if o.mode == OptionMode::Optional { ("[", "]") } else { ("", "") };
                format!(" {l}{}{r}", o.name.to_uppercase())
            } else {
                String::new()
            };
            let shortcut = o.shortcut.map(|s| format!("-{s}|")).unwrap_or_default();
            let negation = if o.mode == OptionMode::Negatable { format!("|--no-{}", o.name) } else { String::new() };
            elements.push(format!("[{shortcut}--{}{value}{negation}]", o.name));
        }
        if !elements.is_empty() && !self.arguments.is_empty() {
            elements.push("[--]".into());
        }
        let mut tail = String::new();
        for a in &self.arguments {
            let mut e = format!("<{}>{}", a.name, if a.is_array { "..." } else { "" });
            if !a.required {
                e = format!("[{e}");
                tail.push(']');
            }
            elements.push(e);
        }
        let mut s = elements.join(" ");
        s.push_str(&tail);
        format!("{} {}", self.name, s).trim().to_string()
    }

    /// Command::getProcessedHelp()
    pub fn processed_help(&self) -> String {
        let help = if self.help.is_empty() { &self.description } else { &self.help };
        help.replace("%command.name%", &self.name).replace("%command.full_name%", &format!("{} {}", sake_script(), self.name))
    }
}

/// $_SERVER['PHP_SELF'] of `vendor/bin/sake` (SAKE_SCRIPT overrides it)
pub fn sake_script() -> String {
    std::env::var("SAKE_SCRIPT").unwrap_or_else(|_| "vendor/bin/sake".into())
}

/// Application::extractNamespace()
pub fn extract_namespace(name: &str, limit: Option<usize>) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    let parts = &parts[..parts.len() - 1];
    let parts = match limit {
        Some(l) => &parts[..l.min(parts.len())],
        None => parts,
    };
    parts.join(":")
}

fn extract_all_namespaces(name: &str) -> Vec<String> {
    let parts: Vec<&str> = name.split(':').collect();
    let mut out: Vec<String> = vec![];
    for p in &parts[..parts.len() - 1] {
        let n = match out.last() {
            Some(l) => format!("{l}:{p}"),
            None => p.to_string(),
        };
        out.push(n);
    }
    out
}

/// Application::getNamespaces()
pub fn namespaces(commands: &[ConsoleCommand]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in commands.iter().filter(|c| !c.hidden) {
        for n in extract_all_namespaces(&c.name).into_iter().chain(c.aliases.iter().flat_map(|a| extract_all_namespaces(a))) {
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// levenshtein()
pub fn levenshtein(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Application::findAlternatives()
pub fn find_alternatives(name: &str, collection: &[String]) -> Vec<String> {
    const THRESHOLD: i64 = 1000;
    let mut alternatives: Vec<(String, i64)> = vec![];
    let get = |alts: &Vec<(String, i64)>, k: &str| alts.iter().position(|(n, _)| n == k);
    for (i, subname) in name.split(':').enumerate() {
        for item in collection {
            let parts: Vec<&str> = item.split(':').collect();
            let pos = get(&alternatives, item);
            match parts.get(i) {
                None => {
                    if let Some(p) = pos {
                        alternatives[p].1 += THRESHOLD;
                    }
                }
                Some(part) => {
                    let lev = levenshtein(subname, part) as i64;
                    if lev as f64 <= subname.len() as f64 / 3.0 || (!subname.is_empty() && part.contains(subname)) {
                        match pos {
                            Some(p) => alternatives[p].1 += lev,
                            None => alternatives.push((item.clone(), lev)),
                        }
                    } else if let Some(p) = pos {
                        alternatives[p].1 += THRESHOLD;
                    }
                }
            }
        }
    }
    for item in collection {
        let lev = levenshtein(name, item) as i64;
        if lev as f64 <= name.len() as f64 / 3.0 || item.contains(name) {
            match get(&alternatives, item) {
                Some(p) => alternatives[p].1 -= lev,
                None => alternatives.push((item.clone(), lev)),
            }
        }
    }
    let mut keys: Vec<String> = alternatives.into_iter().filter(|(_, l)| *l < 2 * THRESHOLD).map(|(k, _)| k).collect();
    // ksort(SORT_NATURAL | SORT_FLAG_CASE)
    keys.sort_by(|a, b| strnatcasecmp(a, b));
    keys.dedup();
    keys
}

/// strnatcasecmp(): case-insensitive, digit runs compared as numbers
fn strnatcasecmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na = std::str::from_utf8(&a[si..i]).unwrap().trim_start_matches('0');
            let nb = std::str::from_utf8(&b[sj..j]).unwrap().trim_start_matches('0');
            let o = na.len().cmp(&nb.len()).then(na.cmp(nb));
            if o != std::cmp::Ordering::Equal {
                return o;
            }
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

fn abbreviation_regex(name: &str, anchored_end: bool, insensitive: bool) -> regex::Regex {
    let expr = name.split(':').map(regex::escape).collect::<Vec<_>>().join("[^:]*:") + "[^:]*";
    let flags = if insensitive { "(?i)" } else { "" };
    let end = if anchored_end { "$" } else { "" };
    regex::Regex::new(&format!("{flags}^{expr}{end}")).unwrap()
}

/// Why find() failed: the exception message and whether it is a CommandNotFoundException with
/// alternatives (for the "Do you want to run … instead?" question)
pub struct NotFound {
    /// The exception message.
    pub message: String,
    /// Suggested alternative command or namespace names.
    pub alternatives: Vec<String>,
    /// True when the namespace (rather than the command) was not found.
    pub namespace_not_found: bool,
}

/// Application::findNamespace()
pub fn find_namespace(commands: &[ConsoleCommand], namespace: &str) -> Result<String, NotFound> {
    let all = namespaces(commands);
    let re = abbreviation_regex(namespace, false, false);
    let found: Vec<&String> = all.iter().filter(|n| re.is_match(n)).collect();
    if found.is_empty() {
        let mut message = format!("There are no commands defined in the \"{namespace}\" namespace.");
        let alternatives = find_alternatives(namespace, &all);
        if !alternatives.is_empty() {
            message.push_str(if alternatives.len() == 1 { "\n\nDid you mean this?\n    " } else { "\n\nDid you mean one of these?\n    " });
            message.push_str(&alternatives.join("\n    "));
        }
        return Err(NotFound { message, alternatives, namespace_not_found: true });
    }
    let exact = found.iter().any(|n| *n == namespace);
    if found.len() > 1 && !exact {
        let list: Vec<String> = found.iter().map(|n| format!("    {n}")).collect();
        return Err(NotFound {
            message: format!("The namespace \"{namespace}\" is ambiguous.\nDid you mean one of these?\n{}.", list.join("\n")),
            alternatives: found.iter().map(|s| s.to_string()).collect(),
            namespace_not_found: true,
        });
    }
    Ok(if exact { namespace.to_string() } else { found[0].clone() })
}

/// Application::find(): the index of the command named (or abbreviated) `name`; `want_help`
/// is the --help flag (get() then answers with the hidden help command)
pub fn find(commands: &[ConsoleCommand], name: &str, want_help: bool) -> Result<usize, NotFound> {
    // has(): names, then aliases
    if let Some(i) = commands.iter().position(|c| c.name == name).or_else(|| commands.iter().position(|c| c.aliases.iter().any(|a| a == name))) {
        return Ok(i);
    }
    // commandLoader names, then the registered commands with their aliases
    let mut all: Vec<String> = vec![];
    for c in commands {
        if !all.contains(&c.name) {
            all.push(c.name.clone());
        }
    }
    for c in commands {
        for a in &c.aliases {
            if !all.contains(a) {
                all.push(a.clone());
            }
        }
    }
    let re = abbreviation_regex(name, false, false);
    let mut matched: Vec<String> = all.iter().filter(|n| re.is_match(n)).cloned().collect();
    if matched.is_empty() {
        let re = abbreviation_regex(name, false, true);
        matched = all.iter().filter(|n| re.is_match(n)).cloned().collect();
    }
    let full = abbreviation_regex(name, true, true);
    if matched.is_empty() || !matched.iter().any(|n| full.is_match(n)) {
        if let Some(pos) = name.rfind(':') {
            find_namespace(commands, &name[..pos])?;
        }
        let mut message = format!("Command \"{name}\" is not defined.");
        let alternatives: Vec<String> = find_alternatives(name, &all)
            .into_iter()
            .filter(|a| lookup(commands, a).map(|i| !commands[i].hidden && !want_help).unwrap_or(false))
            .collect();
        if !alternatives.is_empty() {
            message.push_str(&format!(
                "\n\nDid you mean {}?\n    {}",
                if alternatives.len() == 1 { "this" } else { "one of these" },
                alternatives.join("\n    ")
            ));
        }
        return Err(NotFound { message, alternatives, namespace_not_found: false });
    }
    // filter out aliases of commands that are already on the list
    if matched.len() > 1 {
        let names: Vec<String> = matched.clone();
        matched.retain(|n| {
            let cname = &commands[lookup(commands, n).unwrap()].name;
            cname == n || !names.contains(cname)
        });
        let mut seen = vec![];
        matched.retain(|n| {
            let ok = !seen.contains(n);
            seen.push(n.clone());
            ok
        });
    }
    if matched.len() > 1 {
        let mut unique: Vec<String> = vec![];
        for n in &matched {
            let cname = commands[lookup(commands, n).unwrap()].name.clone();
            if !unique.contains(&cname) {
                unique.push(cname);
            }
        }
        if unique.len() == 1 {
            matched = unique;
        }
    }
    if matched.len() > 1 {
        let usable = terminal_width().saturating_sub(10);
        let max_len = matched.iter().map(|m| m.chars().count()).max().unwrap_or(0);
        let mut abbrevs = vec![];
        let mut visible = vec![];
        for m in &matched {
            let c = &commands[lookup(commands, m).unwrap()];
            if c.hidden {
                continue;
            }
            visible.push(m.clone());
            let a = format!("{m}{} {}", " ".repeat(max_len - m.chars().count()), c.description);
            abbrevs.push(if a.chars().count() > usable { a.chars().take(usable - 3).collect::<String>() + "..." } else { a });
        }
        if visible.len() > 1 {
            let list: Vec<String> = abbrevs.iter().map(|a| format!("    {a}")).collect();
            return Err(NotFound {
                message: format!("Command \"{name}\" is ambiguous.\nDid you mean one of these?\n{}.", list.join("\n")),
                alternatives: visible,
                namespace_not_found: false,
            });
        }
        matched = visible;
    }
    let i = matched.first().and_then(|m| lookup(commands, m));
    match i {
        // get() with --help answers with the (hidden) help command
        Some(i) if !commands[i].hidden && !want_help => Ok(i),
        _ => Err(NotFound { message: format!("The command \"{name}\" does not exist."), alternatives: vec![], namespace_not_found: false }),
    }
}

fn lookup(commands: &[ConsoleCommand], name: &str) -> Option<usize> {
    commands.iter().position(|c| c.name == name).or_else(|| commands.iter().position(|c| c.aliases.iter().any(|a| a == name)))
}

/// Symfony console output: a formatter (PolyOutput's) over stdout or stderr
pub struct ConsoleOutput {
    /// Formatter turning style tags into ANSI codes (or stripping them).
    pub formatter: PolyOutput,
    /// Write to stderr instead of stdout.
    pub stderr: bool,
    /// Output verbosity.
    pub verbosity: Verbosity,
}

impl ConsoleOutput {
    /// Creates an ANSI output; `decorated` enables colours.
    pub fn new(stderr: bool, verbosity: Verbosity, decorated: bool) -> Self {
        ConsoleOutput { formatter: PolyOutput::new(Format::Ansi, verbosity, decorated), stderr, verbosity }
    }

    /// Output::write() at a verbosity (normal or quiet)
    pub fn write_at(&self, text: &str, newline: bool, quiet_level: bool) {
        let level = if quiet_level { Verbosity::Quiet } else { Verbosity::Normal };
        if self.verbosity < level || self.verbosity == Verbosity::Silent {
            return;
        }
        let mut s = self.formatter.format_message(text);
        if newline {
            s.push('\n');
        }
        self.emit(&s);
    }

    /// `Output::write()` at normal verbosity, no newline.
    pub fn write(&self, text: &str) {
        self.write_at(text, false, false);
    }

    /// `Output::writeln()` at normal verbosity.
    pub fn writeln(&self, text: &str) {
        self.write_at(text, true, false);
    }

    /// Output::write() while the output is set to not decorated (MarkdownDescriptor, ReStructuredTextDescriptor)
    pub fn write_undecorated(&self, text: &str) {
        if self.verbosity < Verbosity::Normal {
            return;
        }
        self.emit(&PolyOutput::new(Format::Ansi, self.verbosity, false).format_message(text));
    }

    /// Output::write() with OUTPUT_RAW
    pub fn write_raw(&self, text: &str) {
        if self.verbosity < Verbosity::Normal {
            return;
        }
        self.emit(text);
    }

    fn emit(&self, s: &str) {
        use std::io::Write;
        if self.stderr {
            let _ = std::io::stderr().write_all(s.as_bytes());
        } else {
            crate::orm::db::echo(s);
        }
    }
}

/// OutputFormatter::escape()
pub fn escape(text: &str) -> String {
    let re = regex::Regex::new(r"([^\\]|^)([<>])").unwrap();
    let mut s = text.to_string();
    // twice, as PHP's preg_replace on overlapping matches
    for _ in 0..2 {
        s = re.replace_all(&s, "$1\\$2").to_string();
    }
    s
}

/// TextDescriptor::calculateTotalWidthForOptions()
fn total_width_for_options(options: &[InputOption]) -> usize {
    let mut total = 0;
    for o in options {
        let mut len = 1 + o.shortcut.map(|s| s.chars().count()).unwrap_or(0).max(1) + 4 + o.name.len();
        if o.mode == OptionMode::Negatable {
            len += 6 + o.name.len();
        } else if o.accept_value() {
            len += 1 + o.name.len() + if o.mode == OptionMode::Optional { 2 } else { 0 };
        }
        total = total.max(len);
    }
    total
}

/// TextDescriptor::describeInputDefinition()
pub fn describe_input_definition(out: &ConsoleOutput, options: &[InputOption], arguments: &[InputArgument]) {
    let mut total = total_width_for_options(options);
    for a in arguments {
        total = total.max(a.name.len());
    }
    if !arguments.is_empty() {
        out.write("<comment>Arguments:</comment>");
        for a in arguments {
            out.write("\n");
            let default = match a.default {
                Some(d) => format!("<comment> [default: \"{d}\"]</comment>"),
                None => String::new(),
            };
            out.write(&format!(
                "  <info>{}</info>  {}{}{}",
                a.name,
                " ".repeat(total - a.name.len()),
                a.description.replace('\n', &format!("\n{}", " ".repeat(total + 4))),
                default
            ));
        }
    }
    if !arguments.is_empty() && !options.is_empty() {
        out.write("\n");
        out.write("\n");
    }
    if !options.is_empty() {
        out.write("<comment>Options:</comment>");
        let (later, first): (Vec<&InputOption>, Vec<&InputOption>) = options.iter().partition(|o| o.shortcut.map(|s| s.len() > 1).unwrap_or(false));
        for o in first.into_iter().chain(later) {
            out.write("\n");
            describe_input_option(out, o, total);
        }
    }
}

/// TextDescriptor::describeInputOption()
fn describe_input_option(out: &ConsoleOutput, o: &InputOption, total: usize) {
    let default = match (&o.default, o.accept_value()) {
        (Some(d), true) => format!("<comment> [default: \"{d}\"]</comment>"),
        _ => String::new(),
    };
    let mut value = String::new();
    if o.accept_value() {
        value = format!("={}", o.name.to_uppercase());
        if o.mode == OptionMode::Optional {
            value = format!("[{value}]");
        }
    }
    let synopsis = format!(
        "{}{}",
        o.shortcut.map(|s| format!("-{s}, ")).unwrap_or_else(|| "    ".into()),
        if o.mode == OptionMode::Negatable { format!("--{0}|--no-{0}", o.name) } else { format!("--{}{}", o.name, value) }
    );
    let spacing = total.saturating_sub(synopsis.chars().count());
    let re = regex::Regex::new(r"\s*[\r\n]\s*").unwrap();
    out.write(&format!(
        "  <info>{synopsis}</info>  {}{}{default}{}",
        " ".repeat(spacing),
        re.replace_all(&o.description, format!("\n{}", " ".repeat(total + 4)).as_str()),
        if o.is_array { "<comment> (multiple values allowed)</comment>" } else { "" }
    ));
}

/// TextDescriptor::describeCommand()
pub fn describe_command(out: &ConsoleOutput, c: &ConsoleCommand) {
    let description = &c.description;
    if !description.is_empty() {
        out.write("<comment>Description:</comment>");
        out.write("\n");
        out.write(&format!("  {description}"));
        out.write("\n\n");
    }
    out.write("<comment>Usage:</comment>");
    for usage in std::iter::once(c.short_synopsis()).chain(c.aliases.iter().cloned()) {
        out.write("\n");
        out.write(&format!("  {}", escape(&usage)));
    }
    out.write("\n");
    let mut options = c.options.clone();
    options.extend(application_options());
    out.write("\n");
    describe_input_definition(out, &options, &c.arguments);
    out.write("\n");
    let help = c.processed_help();
    if !help.is_empty() && &help != description {
        out.write("\n");
        out.write("<comment>Help:</comment>");
        out.write("\n");
        out.write(&format!("  {}", help.replace('\n', "\n  ")));
        out.write("\n");
    }
}

/// TextDescriptor::describeApplication() (txt, not raw): the part before the commands
pub fn describe_application_header(out: &ConsoleOutput, long_version: &str) {
    out.write(&format!("{long_version}\n\n"));
    out.write("<comment>Usage:</comment>\n");
    out.write("  command [options] [arguments]\n\n");
    describe_input_definition(out, &application_options(), &[]);
    out.write("\n");
    out.write("\n");
}

/// Application::all($namespace) without the hidden commands
fn visible_in<'a>(commands: &'a [ConsoleCommand], namespace: Option<&str>) -> Vec<&'a ConsoleCommand> {
    commands
        .iter()
        .filter(|c| !c.hidden)
        .filter(|c| namespace.map(|ns| extract_namespace(&c.name, Some(ns.split(':').count())) == ns).unwrap_or(true))
        .collect()
}

/// TextDescriptor::describeApplication() raw_text: "name  description" lines
pub fn describe_application_raw(out: &ConsoleOutput, commands: &[ConsoleCommand], namespace: Option<&str>) {
    let visible = visible_in(commands, namespace);
    let mut sorted = visible.clone();
    sort_commands(&mut sorted);
    // getColumnWidth(): names and aliases
    let width = visible
        .iter()
        .flat_map(|c| std::iter::once(c.name.chars().count()).chain(c.aliases.iter().map(|a| a.chars().count())))
        .max()
        .unwrap_or(0)
        + 2;
    for c in sorted {
        // writeText() with raw_text: strip_tags(), then a formatted write
        out.write(&strip_tags(&format!("{:<width$} {}", c.name, c.description)));
        out.write("\n");
    }
}

/// PHP strip_tags() for the tag shapes console texts use
fn strip_tags(text: &str) -> String {
    regex::Regex::new(r"<[^<>]*>").unwrap().replace_all(text, "").into_owned()
}

/// ApplicationDescription::sortCommands(): global namespace first, then namespaces, each by name
fn sort_commands(cmds: &mut [&ConsoleCommand]) {
    let key = |c: &ConsoleCommand| {
        let ns = extract_namespace(&c.name, Some(1));
        (!ns.is_empty(), ns, c.name.clone())
    };
    cmds.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.as_bytes().cmp(kb.1.as_bytes())).then(ka.2.as_bytes().cmp(kb.2.as_bytes()))
    });
}

/// TextDescriptor::describeApplication() (txt, not raw): the commands of `namespace` (the namespace
/// findNamespace() resolved `described_namespace` to)
pub fn describe_application(out: &ConsoleOutput, commands: &[ConsoleCommand], described_namespace: Option<&str>, namespace: Option<&str>) {
    // ApplicationDescription::inspectApplication() + sortCommands(): global namespace first
    let visible = visible_in(commands, namespace);
    let mut groups: Vec<(String, Vec<&ConsoleCommand>)> = vec![];
    for c in &visible {
        let key = extract_namespace(&c.name, Some(1));
        let key = if key.is_empty() { "_global".to_string() } else { key };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(c),
            None => groups.push((key, vec![c])),
        }
    }
    groups.sort_by(|a, b| match (a.0 == "_global", b.0 == "_global") {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.0.as_bytes().cmp(b.0.as_bytes()),
    });
    for g in groups.iter_mut() {
        g.1.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    }
    let width = visible.iter().map(|c| c.name.chars().count()).max().unwrap_or(0) + 2;
    match described_namespace {
        Some(ns) => out.write(&format!("<comment>Available commands for the \"{ns}\" namespace:</comment>")),
        None => out.write("<comment>Available commands:</comment>"),
    }
    for (ns, cmds) in &groups {
        if described_namespace.is_none() && ns != "_global" {
            out.write("\n");
            out.write(&format!(" <comment>{ns}</comment>"));
        }
        for c in cmds {
            out.write("\n");
            let aliases = if c.aliases.is_empty() { String::new() } else { format!("[{}] ", c.aliases.join("|")) };
            out.write(&format!("  <info>{}</info>{}{aliases}{}", c.name, " ".repeat(width - c.name.chars().count()), c.description));
        }
    }
    out.write("\n");
}

/// Application::doRenderThrowable() for a console exception (no class/trace below -v)
pub fn render_throwable(out: &ConsoleOutput, message: &str, class: &str, verbose: bool) {
    let message = message.trim();
    let width = terminal_width().saturating_sub(1);
    let mut len = 0;
    let title = format!("  [{class}]  ");
    if message.is_empty() || verbose {
        len = title.chars().count();
    }
    let mut lines: Vec<(String, usize)> = vec![];
    for line in message.split('\n') {
        let line = line.trim_end_matches('\r');
        for chunk in split_by_width(line, width.saturating_sub(4)) {
            let l = chunk.chars().count() + 4;
            len = len.max(l);
            lines.push((chunk, l));
        }
    }
    let mut messages: Vec<String> = vec![];
    let empty = format!("<error>{}</error>", " ".repeat(len));
    messages.push(empty.clone());
    if message.is_empty() || verbose {
        messages.push(format!("<error>{title}{}</error>", " ".repeat(len.saturating_sub(title.chars().count()))));
    }
    for (l, ll) in &lines {
        messages.push(format!("<error>  {}  {}</error>", escape(l), " ".repeat(len - ll)));
    }
    messages.push(empty);
    messages.push(String::new());
    for m in messages {
        out.write_at(&m, true, true);
    }
}

/// Application::splitStringByWidth()
fn split_by_width(s: &str, width: usize) -> Vec<String> {
    if width == 0 || s.chars().count() <= width {
        return vec![s.to_string()];
    }
    let chars: Vec<char> = s.chars().collect();
    chars.chunks(width).map(|c| c.iter().collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternatives_and_levenshtein() {
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        let all: Vec<String> = ["db:build", "db:defaults", "flush", "tasks:InvalidateAllSessions"].iter().map(|s| s.to_string()).collect();
        assert_eq!(find_alternatives("da", &all), vec!["tasks:InvalidateAllSessions".to_string()]);
        assert!(find_alternatives("bogus", &all).is_empty());
    }

    #[test]
    fn option_widths() {
        assert_eq!(total_width_for_options(&application_options()), 20);
    }
}
