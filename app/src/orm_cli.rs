//! `ss-rust orm`: the ORM script interpreter of tools/orm-php.php (same commands, same output),
//! used by tools/orm-compare.sh to compare writes with PHP. Only for `ss_rust_orm_*` databases.

use framework::orm::data_object::DataObject;
use framework::orm::has_many_list::HasManyList;
use framework::orm::many_many_list::ManyManyList;
use framework::orm::relation::Relation;
use framework::orm::unsaved_relation_list::UnsavedItem;
use framework::orm::DataStore;
use framework::orm::Stage;
use framework::php_serialize::PhpValue;
use versioned::change_set::ChangeSet;
use versioned::change_set_item::{self as csi, ChangeType};
use versioned::versioned as v;

/// `call $n method`: the argument-less methods of ChangeSet / ChangeSetItem
fn call(
    ds: &DataStore,
    o: &mut DataObject,
    m: &str,
    i18n: &framework::view::i18n::Translator,
) -> Result<PhpValue, framework::orm::data_object::OrmError> {
    let opt = |s: Option<String>| s.map(PhpValue::Str).unwrap_or(PhpValue::Null);
    Ok(match (o.class(), m) {
        (_, "canView" | "canEdit" | "canCreate" | "canDelete") if o.class() == versioned::change_set::CLASS || o.class() == csi::CLASS => {
            PhpValue::Bool(csi::can(ds))
        }
        (versioned::change_set::CLASS, m) => match m {
            "canPublish" => PhpValue::Bool(ChangeSet::can_publish(ds, o)?),
            "canRevert" => PhpValue::Bool(ChangeSet::can_revert(ds, o)?),
            "hasChanges" => PhpValue::Bool(ChangeSet::has_changes(ds, o)?),
            "isSynced" => PhpValue::Bool(ChangeSet::is_synced(ds, o)?),
            "getDetails" => PhpValue::Str(ChangeSet::details(ds, o, i18n)?),
            "getStateLabel" => opt(ChangeSet::state_label(o, i18n)),
            "getChangesCount" => PhpValue::Int(ChangeSet::changes_count(ds, o)? as i64),
            "getPublisherName" => opt(ChangeSet::publisher_name(ds, o)?),
            _ => PhpValue::Str(format!("? {m}")),
        },
        (csi::CLASS, m) => match m {
            "canPublish" => PhpValue::Bool(csi::can_publish(ds, o)?),
            "canRevert" => PhpValue::Bool(csi::can_revert(ds, o)?),
            "hasChange" => PhpValue::Bool(csi::has_change(ds, o)?),
            "revert" => {
                csi::revert(ds, o)?;
                PhpValue::Null
            }
            "getChangeType" => PhpValue::Str(
                match csi::get_change_type(ds, o)? {
                    ChangeType::None => "none",
                    ChangeType::Created => "created",
                    ChangeType::Deleted => "deleted",
                    ChangeType::Modified => "modified",
                }
                .into(),
            ),
            _ => PhpValue::Str(format!("? {m}")),
        },
        // Versioned / RecursivePublishable state of any record
        (_, "isOnDraft") => PhpValue::Bool(v::is_on_draft(ds, o)?),
        (_, "isPublished") => PhpValue::Bool(v::is_published(ds, o)?),
        (_, "isArchived") => PhpValue::Bool(v::is_archived(ds, o)?),
        (_, "isOnLiveOnly") => PhpValue::Bool(v::is_on_live_only(ds, o)?),
        (_, "isOnDraftOnly") => PhpValue::Bool(v::is_on_draft_only(ds, o)?),
        (_, "isModifiedOnDraft") => PhpValue::Bool(v::is_modified_on_draft(ds, o)?),
        (_, "stagesDiffer") => PhpValue::Bool(v::stages_differ(ds, o)?),
        (_, "stagesDifferRecursive") => PhpValue::Bool(v::stages_differ_recursive(ds, o)?),
        (_, "isLatestVersion") => PhpValue::Bool(v::is_latest_version(ds, o)?),
        (_, "isLiveVersion") => PhpValue::Bool(v::is_live_version(ds, o)?),
        (_, "isLatestDraftVersion") => PhpValue::Bool(v::is_latest_draft_version(ds, o)?),
        (_, "canPublish") => PhpValue::Bool(v::can_publish(ds, o)),
        (_, "canUnpublish") => PhpValue::Bool(v::can_unpublish(ds, o)),
        (_, "canRevertToLive") => PhpValue::Bool(v::can_revert_to_live(ds, o)?),
        (_, "canRestoreToDraft") => PhpValue::Bool(v::can_restore_to_draft(ds, o)),
        (_, "canViewVersioned") => PhpValue::Bool(v::can_view_versioned(ds, o)?),
        // DataObject::canDelete(): the Versioned vote, else the class's canDelete()
        (_, "canDelete") => PhpValue::Bool(v::can_delete(ds, o)?.unwrap_or_else(|| versioned::permissions::of(o.class()).can_delete(ds, o))),
        (_, "hasOwned") => PhpValue::Bool(versioned::recursive_publishable::has_owned(ds, o, ds.get_stage())?),
        _ => PhpValue::Str(format!("? {m}")),
    })
}

/// var_export() of a scalar
fn var_export(v: &PhpValue) -> String {
    match v {
        PhpValue::Null => "NULL".into(),
        PhpValue::Bool(b) => b.to_string(),
        PhpValue::Int(i) => i.to_string(),
        PhpValue::Float(f) if f.fract() == 0.0 && f.is_finite() => format!("{f:.1}"),
        PhpValue::Str(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
        other => other.to_php_string(),
    }
}

/// `Field=value` pairs: bare or "quoted" (C escapes), `null` = NULL
/// `eager:A.B` of tools/orm-php.php: the record with the relations of the chain (E[…] an eager loaded list,
/// L[…] a relation list)
fn eager_dump(ds: &framework::orm::DataStore, o: &DataObject, parts: &[&str]) -> Result<String, framework::orm::data_object::OrmError> {
    use framework::orm::eager_loaded_list::EagerLoaded;
    let s = format!("#{}", o.id());
    let Some((rel, rest)) = parts.split_first() else { return Ok(s) };
    let (kind, items): (&str, Vec<DataObject>) = match o.get_eager_loaded_data(rel) {
        Some(EagerLoaded::Record(r)) => {
            let r = r.borrow().clone();
            return Ok(format!("{s}{{{rel}:{}}}", eager_dump(ds, &r, rest)?));
        }
        Some(EagerLoaded::List(l)) => ("E", l.borrow().to_vec()),
        None => {
            if let Some(class) = framework::orm::data_object_schema::DataObjectSchema::has_one_component(o.class(), rel) {
                let r = o.get_component(ds, rel)?.unwrap_or_else(|| DataObject::create(ds, &class));
                return Ok(format!("{s}{{{rel}:{}}}", eager_dump(ds, &r, rest)?));
            }
            let list = match framework::orm::has_many_list::HasManyList::for_relation(o, rel) {
                Some(h) => h.list()?,
                None => framework::orm::many_many_list::ManyManyList::for_relation(o, rel).map(|m| m.list()).ok_or_else(|| exception(&format!("no relation {rel}")))?,
            };
            ("L", list.to_vec(ds)?)
        }
    };
    let mut out = vec![];
    for i in &items {
        out.push(eager_dump(ds, i, rest)?);
    }
    Ok(format!("{s}{{{rel}:{kind}[{}]}}", out.join(",")))
}

fn args_of(s: &str) -> Vec<(String, PhpValue)> {
    let re = regex::Regex::new(r#"(\S+?)=("(?:[^"\\]|\\.)*"|\S*)"#).unwrap();
    re.captures_iter(s)
        .map(|c| {
            let v = &c[2];
            let v = if v.len() >= 2 && v.starts_with('"') {
                PhpValue::Str(unescape(&v[1..v.len() - 1]))
            } else if v == "null" {
                PhpValue::Null
            } else {
                PhpValue::Str(v.to_string())
            };
            (c[1].to_string(), v)
        })
        .collect()
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// an exception of the framework as "Class: message" as an OrmError
fn exception(e: &str) -> framework::orm::data_object::OrmError {
    use framework::orm::data_object::OrmError;
    match e.split_once(": ") {
        Some(("LogicException", m)) => OrmError::logic(m),
        Some(("InvalidArgumentException", m)) => OrmError::invalid_argument(m),
        // another class (Exception, InjectorNotFoundException, …): the CLI process ends soon, so leak its name
        Some((class, m)) if !class.contains(' ') => OrmError { class: Box::leak(class.to_string().into_boxed_str()), message: m.into(), result: None },
        Some(_) => OrmError::invalid_argument(e),
        None => OrmError::invalid_argument(e),
    }
}

pub fn run(ds: &mut DataStore, db_name: &str, script: &str) -> String {
    let mut out = String::new();
    if !db_name.starts_with("ss_rust_orm_") {
        eprintln!("only for ss_rust_orm_* (got {db_name})");
        std::process::exit(1);
    }
    let mut objs: Vec<Option<DataObject>> = vec![];
    // the script runs outside VersionedHTTPMiddleware: no reading mode, so reads and writes use the draft tables
    ds.set_stage(Stage::Draft);
    // i18n::get_locale() of a CLI script
    let i18n = framework::view::i18n::Translator::load("en_US", &[]);
    // the full translator (i18n::_t() with the language files) for the siteconfig / errorpage commands
    let lang = || framework::view::i18n::Translator::load("en_US", &framework::view::i18n::lang_dirs(&ds.base_path, &["themes/startup-theme"]));
    let idx = |n: &str| n.trim_start_matches('$').parse::<usize>().unwrap_or(0).saturating_sub(1);
    for line in script.trim().lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (cmd, rest) = line.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((line, ""));
        // Security::setCurrentUser()
        if cmd == "member" {
            let id: i64 = rest.parse().unwrap_or(0);
            ds.viewer = framework::security::Member::by_id(ds, id).map(std::rc::Rc::new);
            out.push_str(&format!("member {rest}\n"));
            continue;
        }
        let ds: &DataStore = ds;
        let res: Result<(), framework::orm::data_object::OrmError> = (|| {
            match cmd {
                "new" => {
                    let (cls, a) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                    let mut o = DataObject::create(ds, cls);
                    for (k, v) in args_of(a) {
                        o.set(ds, &k, v);
                    }
                    objs.push(Some(o));
                    out.push_str(&format!("${} = new {cls}\n", objs.len()));
                }
                "get" => {
                    let (cls, id) = rest.split_once(char::is_whitespace).unwrap_or((rest, "0"));
                    let o = DataObject::get_by_id(ds, cls, id.trim().parse().unwrap_or(0))?;
                    objs.push(o);
                    out.push_str(&format!("${} = get {cls} {}\n", objs.len(), id.trim()));
                }
                "set" => {
                    let (n, a) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                    if let Some(Some(o)) = objs.get_mut(idx(n)) {
                        for (k, v) in args_of(a) {
                            o.set(ds, &k, v);
                        }
                    }
                }
                "write" => {
                    if let Some(Some(o)) = objs.get_mut(idx(rest)) {
                        let id = o.write(ds)?;
                        out.push_str(&format!("write {rest} -> {id}\n"));
                    }
                }
                "delete" => {
                    if let Some(Some(o)) = objs.get_mut(idx(rest)) {
                        o.delete(ds)?;
                        out.push_str(&format!("delete {rest}\n"));
                    }
                }
                "stage" => {
                    if let Some(st) = Stage::from_name(rest) {
                        ds.set_stage(st);
                    }
                    out.push_str(&format!("stage {rest}\n"));
                }
                "publishRecursive" => {
                    if let Some(Some(o)) = objs.get_mut(idx(rest)) {
                        let r = versioned::recursive_publishable::publish_recursive(ds, o, &i18n)?;
                        out.push_str(&format!("{cmd} {rest} -> {r}\n"));
                    }
                }
                "publish" | "unpublish" | "archive" => {
                    if let Some(Some(o)) = objs.get_mut(idx(rest)) {
                        let r = match cmd {
                            "publish" => v::publish_single(ds, o)?,
                            "unpublish" => v::do_unpublish(ds, o)?,
                            _ => v::do_archive(ds, o)?,
                        };
                        out.push_str(&format!("{cmd} {rest} -> {r}\n"));
                    }
                }
                "writeToStage" | "deleteFromStage" | "copyToStage" => {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let st = |i: usize| p.get(i).and_then(|s| Stage::from_name(s)).unwrap_or(Stage::Draft);
                    if let Some(Some(o)) = objs.get_mut(idx(p.first().copied().unwrap_or(""))) {
                        let r = match cmd {
                            "writeToStage" => v::write_to_stage(ds, o, st(1))?.to_string(),
                            "deleteFromStage" => {
                                v::delete_from_stage(ds, o, st(1))?;
                                "NULL".into()
                            }
                            _ => {
                                v::copy_version_to_stage(ds, o, st(1), st(2))?;
                                "NULL".into()
                            }
                        };
                        out.push_str(&format!("{cmd} {rest} -> {r}\n"));
                    }
                }
                "rollback" | "getAtVersion" => {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let ver = p.get(1).copied().unwrap_or("");
                    let vr = match ver.parse::<i64>() {
                        Ok(n) => v::VersionRef::Number(n),
                        Err(_) => v::VersionRef::Stage(Stage::from_name(ver).unwrap_or(Stage::Draft)),
                    };
                    let mut r = None;
                    if let Some(Some(o)) = objs.get_mut(idx(p.first().copied().unwrap_or(""))) {
                        r = if cmd == "rollback" {
                            versioned::recursive_publishable::rollback_recursive(ds, o, Some(vr))?
                        } else {
                            v::get_at_version(ds, o, Some(vr))?
                        };
                    }
                    let desc = r.as_ref().map(|o| format!("{}#{}", o.class(), o.id())).unwrap_or_else(|| "NULL".into());
                    objs.push(r);
                    out.push_str(&format!("${} = {cmd} {rest} -> {desc}\n", objs.len()));
                }
                "versions" => {
                    if let Some(Some(o)) = objs.get(idx(rest)) {
                        for x in v::get_all_versions(ds, o.class(), o.id())? {
                            let b = |f: &str| if x.get_field(f).truthy() { "1" } else { "0" };
                            out.push_str(&format!(
                                "  {} {}{}{} {} {}\n",
                                x.get_field("Version").to_php_string(),
                                b("WasPublished"),
                                b("WasDeleted"),
                                b("WasDraft"),
                                x.get_str("ClassName"),
                                x.get_str("Title")
                            ));
                        }
                    }
                }
                // cms: `siteTreeFilter <CMSSiteTreeFilter_X|all>` – getFilteredPages(SiteTree::get()) as
                // ID:Version:ClassName:Title sorted by ID; `all` lists get_all_filters()
                "siteTreeFilter" => {
                    use cms::controllers::cms_site_tree_filter as f;
                    if rest == "all" {
                        out.push_str("siteTreeFilter all ->");
                        for (c, t) in f::get_all_filters(&lang()) {
                            out.push_str(&format!(" {c}={t}"));
                        }
                        out.push('\n');
                    } else if let Some(filter) = f::by_class(&format!("SilverStripe\\CMS\\Controllers\\{rest}")) {
                        let list = filter.get_filtered_pages(framework::orm::data_list::DataList::create(cms::model::site_tree::CLASS));
                        let mut rows: Vec<(i64, String)> = list
                            .to_vec(ds)?
                            .iter()
                            .map(|x| (x.id(), format!("{}:{}:{}:{}", x.id(), x.get_field("Version").to_php_string(), x.class(), x.get_str("Title"))))
                            .collect();
                        rows.sort_by_key(|r| r.0);
                        out.push_str(&format!("siteTreeFilter {rest} ({}) ->", list.count(ds)?));
                        for (_, r) in rows {
                            out.push_str(&format!(" {r}"));
                        }
                        out.push('\n');
                    }
                }
                // cms: `siteTreeSearch <query string>` – SiteTree::getDefaultSearchContext()->getQuery($params)
                "siteTreeSearch" => {
                    let params: Vec<(String, PhpValue)> =
                        framework::control::parse_query(rest).into_iter().map(|(k, v)| (k, PhpValue::Str(v))).collect();
                    let mut ctx = cms::search::site_tree_search_context::SiteTreeSearchContext::default_for_site_tree();
                    match ctx.get_query(params, None) {
                        Ok(list) => {
                            let mut rows: Vec<(i64, String)> = list
                                .to_vec(ds)?
                                .iter()
                                .map(|x| (x.id(), format!("{}:{}:{}", x.id(), x.get_field("Version").to_php_string(), x.get_str("Title"))))
                                .collect();
                            rows.sort_by_key(|r| r.0);
                            out.push_str(&format!("siteTreeSearch {rest} ({}) ->", list.count(ds)?));
                            for (_, r) in rows {
                                out.push_str(&format!(" {r}"));
                            }
                            out.push('\n');
                        }
                        Err(e) => out.push_str(&format!("siteTreeSearch {rest} -> EXCEPTION {e}\n")),
                    }
                }
                "owners" => {
                    let mut p = rest.split_whitespace();
                    if let Some(Some(o)) = objs.get(idx(p.next().unwrap_or(""))) {
                        let recursive = p.next() != Some("nonrecursive");
                        out.push_str(&format!("owners {rest} ->"));
                        for x in versioned::recursive_publishable::find_owners(ds, o, ds.get_stage(), recursive)? {
                            out.push_str(&format!(" {}#{}", x.class(), x.id()));
                        }
                        out.push('\n');
                    }
                }
                "versionList" => {
                    let mut p = rest.split_whitespace();
                    if let Some(Some(o)) = objs.get(idx(p.next().unwrap_or(""))) {
                        let fields: Vec<&str> = p.collect();
                        for x in v::versions(ds, o)? {
                            out.push_str(&format!(
                                "  {} {} {} {} {}",
                                x.object.get_field("Version").to_php_string(),
                                x.published_class(),
                                x.published(),
                                x.live_version(ds)?,
                                x.latest_draft_version(ds)?
                            ));
                            for f in &fields {
                                match x.rel_field(ds, f) {
                                    Ok(r) => out.push_str(&format!(" | {f}={}", var_export(&r))),
                                    Err(e) => out.push_str(&format!(" | {f} error {}", e.message)),
                                }
                            }
                            out.push('\n');
                        }
                    }
                }
                "diff" | "compareVersions" => {
                    use versioned::data_differencer::DataDifferencer;
                    let mut p = rest.split_whitespace();
                    let a = objs.get(idx(p.next().unwrap_or(""))).cloned().flatten();
                    if let Some(o) = a {
                        let diffed = if cmd == "diff" {
                            let b = p.next().and_then(|x| objs.get(idx(x)).cloned().flatten());
                            let ignore: Vec<&str> = p.collect();
                            let d = DataDifferencer::new(Some(o.clone()), b).ignore_fields(&ignore);
                            out.push_str(&format!("  changed: {}\n", d.changed_field_names().join(",")));
                            for c in d.changed_fields(&|_, f| f.to_string()) {
                                out.push_str(&format!("  field {}: {}\n", c.name, c.diff));
                            }
                            d.diffed_data(ds)?
                        } else {
                            let from: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                            let to: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                            v::compare_versions(ds, &o, from, to)?
                        };
                        // the fields diffedData() set to an HTMLFragment
                        let mut changed: Vec<(String, String)> =
                            diffed.html_fields.iter().map(|f| (f.clone(), diffed.object.get_str(f))).collect();
                        changed.sort();
                        for (k, val) in changed {
                            out.push_str(&format!("  diffed {k}: {val}\n"));
                        }
                    }
                }
                "show" => {
                    let mut p = rest.split_whitespace();
                    if let Some(Some(o)) = objs.get(idx(p.next().unwrap_or(""))) {
                        for f in p {
                            out.push_str(&format!("  {f} = {}\n", var_export(&o.getter(ds, &f.to_lowercase()).unwrap_or_else(|| o.get_field(f)))));
                        }
                    }
                }
                // siteconfig / errorpage commands (tools/orm-php.php)
                "requireDefaultRecords" => {
                    let msgs = match rest {
                        siteconfig::site_config::CLASS => siteconfig::SiteConfig::require_default_records(ds, &lang())?,
                        errorpage::error_page::CLASS => errorpage::error_page::ErrorPage::require_default_records(ds, &lang())?,
                        _ => vec![],
                    };
                    // DBSchemaManager::alterationMessage() on the CLI
                    for (message, ty) in msgs {
                        let sign = match ty {
                            "created" | "changed" | "repaired" => '+',
                            "obsolete" | "deleted" => '-',
                            "notice" => '*',
                            "error" => '!',
                            _ => ' ',
                        };
                        out.push_str(&format!("  {sign} {message}\n"));
                    }
                    out.push_str(&format!("requireDefaultRecords {rest}\n"));
                }
                "relate" => {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let ids: Vec<i64> = p.iter().skip(2).filter_map(|i| i.parse().ok()).collect();
                    match objs.get(idx(p.first().copied().unwrap_or(""))) {
                        Some(Some(o)) if o.class() == siteconfig::site_config::CLASS => {
                            siteconfig::site_config::set_by_id_list(ds, o.id(), p.get(1).copied().unwrap_or(""), &ids);
                            out.push_str(&format!("relate {rest}\n"));
                        }
                        Some(Some(o)) if o.id() == 0 => {
                            let rel = p.get(1).copied().unwrap_or("");
                            if let Some(Some(o)) = objs.get_mut(idx(p.first().copied().unwrap_or(""))) {
                                if let Some(l) = o.unsaved_relation(rel) {
                                    l.set_by_id_list(ds, &ids)?;
                                }
                            }
                            out.push_str(&format!("relate {rest}\n"));
                        }
                        Some(Some(o)) => {
                            let rel = p.get(1).copied().unwrap_or("");
                            if let Some(mut l) = HasManyList::for_relation(o, rel) {
                                l.set_by_id_list(ds, &ids)?;
                            } else if let Some(l) = ManyManyList::for_relation(o, rel) {
                                l.set_by_id_list(ds, &ids)?;
                            }
                            out.push_str(&format!("relate {rest}\n"));
                        }
                        _ => out.push_str(&format!("? {line}\n")),
                    }
                }
                // has_many / many_many lists (tools/orm-php.php): `listAdd $n rel ID`, `listRemove $n rel ID`,
                // `listRemoveAll $n rel`, `listIDs $n rel` (sorted by ID)
                // DataList (tools/orm-php.php): aggregates, exists(), filterByList()/excludeByList(), union()
                "extensions" | "extHas" | "extAdd" | "extRemove" | "extSources" => {
                    use framework::core::extensible::Extensible as X;
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let line = match cmd {
                        "extensions" => format!("{cmd} {rest} -> {}", X::get_extensions(p[0], true).join(",")),
                        "extHas" => format!("{cmd} {rest} -> {}", X::has_extension(p[0], p[1], p.get(2).is_some_and(|s| *s != "0"))),
                        "extAdd" => {
                            let r = X::add_extension(p[0], p[1]).map_err(|e| framework::orm::data_object::OrmError { class: "InvalidArgumentException", message: e, result: None })?;
                            format!("{cmd} {rest} -> {r}")
                        }
                        "extRemove" => {
                            X::remove_extension(p[0], p[1]);
                            format!("{cmd} {rest}")
                        }
                        _ => {
                            let s = X::get_extra_config_sources(p[0]).map_err(|e| framework::orm::data_object::OrmError { class: "InvalidArgumentException", message: e, result: None })?;
                            // array_filter($s, 'is_string'): the extension classes
                            let classes = s.map(|s| {
                                s.into_iter()
                                    .filter_map(|e| match e {
                                        framework::core::extensible::ExtraConfigSource::Class(c) => Some(c),
                                        _ => None,
                                    })
                                    .collect::<Vec<_>>()
                                    .join(",")
                            });
                            format!("{cmd} {rest} -> {}", classes.unwrap_or_else(|| "NULL".into()))
                        }
                    };
                    out.push_str(&line);
                    out.push('\n');
                }
                "duplicate" | "duplicateWithChildren" => {
                    use framework::orm::data_list::DataList;
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let c = if cmd == "duplicate" {
                        let o = objs.get(idx(p[0])).cloned().flatten().ok_or_else(|| exception("Error: Call to a member function duplicate() on null"))?;
                        o.duplicate(ds, true, p.get(1).map(|r| r.split(',').map(String::from).collect()))?
                    } else {
                        let o = DataList::create(p[0]).by_id(ds, p[1].parse().unwrap_or(0))?.ok_or_else(|| exception("Error: Call to a member function duplicateWithChildren() on null"))?;
                        framework::orm::hierarchy::hierarchy::Hierarchy::duplicate_with_children(ds, &o)?
                    };
                    let id = c.id();
                    objs.push(Some(c));
                    out.push_str(&format!("${} = {cmd} {rest} -> {id}\n", objs.len()));
                }
                "hierPrepopulate" => {
                    use framework::orm::hierarchy::hierarchy::Hierarchy as H;
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let ids: Option<Vec<i64>> = p.get(1).map(|l| l.split(',').filter_map(|i| i.parse().ok()).collect());
                    H::prepopulate_numchildren_cache(ds, p[0], ids.as_deref())?;
                    out.push_str(&format!("{cmd} {rest} -> {}\n", H::num_children_cache_is_populated(p[0])));
                }
                "markedSet" => {
                    use framework::orm::data_list::DataList;
                    use framework::orm::hierarchy::hierarchy::Hierarchy as H;
                    use framework::orm::hierarchy::marked_set::MarkedSet;
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let cls = p[0];
                    let by_id = |id: i64| DataList::create(cls).by_id(ds, id).ok().flatten();
                    let root = by_id(p[1].parse().unwrap_or(0)).ok_or_else(|| exception("Error: root not found"))?;
                    let mut set = MarkedSet::new(
                        root,
                        |n: &DataObject| n.id(),
                        |n: &DataObject| H::all_children(n).to_vec(ds).unwrap_or_default(),
                        |n: &DataObject| H::num_children(ds, n, true).unwrap_or(0) as usize,
                        p[2].parse().unwrap_or(0),
                        p[3].parse().unwrap_or(0),
                    );
                    let mut i = 4;
                    if let Some((f, v)) = p.get(i).and_then(|a| a.split_once('=')) {
                        let values: Vec<PhpValue> = v.split(',').map(|x| PhpValue::Str(x.to_string())).collect();
                        set.set_marking_filter(f, values, |n: &DataObject, name: &str| n.get_field(name));
                        i += 1;
                    }
                    set.mark_partial_tree();
                    if let (Some(m), Some(id)) = (p.get(i), p.get(i + 1).and_then(|x| x.parse::<i64>().ok())) {
                        if *m == "markToExpose" {
                            if let Some(n) = by_id(id) {
                                let mut stack: Vec<i64> = H::get_ancestors(ds, &n, true)?.iter().map(|a| a.id()).collect();
                                stack.reverse();
                                set.mark_to_expose(&stack);
                            }
                        } else {
                            set.mark_by_id(id, false);
                        }
                    }
                    let line: Vec<String> = set
                        .marked_node_ids()
                        .iter()
                        .map(|id| format!("{id}:{}", by_id(*id).map(|n| set.marking_classes(&n)).unwrap_or_default().replace(' ', ".")))
                        .collect();
                    out.push_str(&format!("{cmd} {rest} -> {}\n", line.join(" ")));
                }
                "hier" => {
                    use framework::orm::data_list::DataList;
                    use framework::orm::hierarchy::hierarchy::Hierarchy as H;
                    let p: Vec<&str> = rest.splitn(4, char::is_whitespace).collect();
                    let o = DataList::create(p[1]).by_id(ds, p[2].parse().unwrap_or(0))?.ok_or_else(|| exception("Error: Call to a member function on null"))?;
                    let args: Vec<&str> = p.get(3).map(|a| a.split('|').collect()).unwrap_or_default();
                    let flag = |i: usize, d: bool| args.get(i).map(|a| *a != "0" && !a.is_empty()).unwrap_or(d);
                    let ids = |l: Vec<framework::orm::data_object::DataObject>| l.iter().map(|x| x.id().to_string()).collect::<Vec<_>>().join(",");
                    let opt = |v: Option<String>| var_export(&v.map(PhpValue::Str).unwrap_or(PhpValue::Null));
                    let res = match p[0] {
                        "stageChildren" => ids(H::stage_children(&o, flag(0, false), flag(1, false)).to_vec(ds)?),
                        "AllChildren" => ids(H::all_children(&o).to_vec(ds)?),
                        "liveChildren" => ids(H::live_children(&o, flag(0, false), flag(1, false))?.to_vec(ds)?),
                        "AllHistoricalChildren" => ids(H::all_historical_children(&o)?.to_vec(ds)?),
                        "numHistoricalChildren" => H::num_historical_children(ds, &o)?.to_string(),
                        "numChildren" => H::num_children(ds, &o, flag(0, true))?.to_string(),
                        "getDescendantIDList" => H::get_descendant_id_list(ds, &o)?.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","),
                        "getParent" => H::get_parent(ds, &o, args.first().copied())?.map(|x| format!("#{}", x.id())).unwrap_or_else(|| "NULL".into()),
                        "getAncestors" => ids(H::get_ancestors(ds, &o, flag(0, false))?),
                        "getBreadcrumbs" => var_export(&PhpValue::Str(H::get_breadcrumbs(ds, &o, args.first().copied().unwrap_or(" &raquo; "))?)),
                        "getTreeTitle" => var_export(&PhpValue::Str(H::get_tree_title(&o))),
                        "getSortField" => opt(H::get_sort_field(o.class())),
                        "defaultParent" => opt(H::default_parent(o.class())),
                        "defaultChild" => opt(H::default_child(o.class())),
                        "allowedChildren" => H::allowed_children(o.class()).join(","),
                        "getHierarchyBaseClass" => var_export(&PhpValue::Str(H::get_hierarchy_base_class(o.class()))),
                        "canBeRoot" => H::can_be_root(o.class()).to_string(),
                        m => format!("? {m}"),
                    };
                    out.push_str(&format!("{cmd} {rest} -> {res}\n"));
                }
                "membersByPermission" | "groupsByPermission" => {
                    // `membersByPermission CODE[,CODE]` / `groupsByPermission CODE[,CODE]`: the record IDs of
                    // Permission::get_members_by_permission() / get_groups_by_permission()
                    use framework::security::permission::Permission;
                    let codes: Vec<&str> = rest.trim().split(',').collect();
                    let ids = if cmd == "groupsByPermission" { Permission::get_groups_by_permissions(ds, &codes) } else { Permission::get_members_by_permission(ds, &codes) };
                    out.push_str(&format!("{cmd} {rest} -> {}\n", serde_json::json!(ids)));
                }
                "permissionsForMember" | "groupList" => {
                    // `permissionsForMember ID` / `groupList ID`: Permission::permissions_for_member() / groupList()
                    use framework::security::permission::Permission;
                    let id: i64 = rest.trim().parse().unwrap_or(0);
                    let res = if cmd == "groupList" {
                        serde_json::json!(Permission::group_list(ds, id))
                    } else {
                        serde_json::json!(Permission::permissions_for_member(ds, id))
                    };
                    out.push_str(&format!("{cmd} {rest} -> {res}\n"));
                }
                "flushCache" => {
                    // `flushCache Class`: singleton(Class)->flushCache() (DataObject: all the caches)
                    DataObject::create(ds, rest).flush_cache(ds, true);
                    out.push_str(&format!("{cmd} {rest}\n"));
                }
                "dbQuery" => {
                    use framework::orm::connect::database_exception::{DatabaseException, DUPLICATE_ENTRY_EXCEPTION};
                    let res = match ds.prepared(rest, &[]) {
                        Ok(_) => "ok".to_string(),
                        Err(e) => match DatabaseException::parse(&e) {
                            Some(d) => {
                                let dup = if d.class == DUPLICATE_ENTRY_EXCEPTION { serde_json::json!([d.key_name, d.duplicated_value]) } else { serde_json::Value::Null };
                                format!("{} {}", d.class, serde_json::json!([d.message, rest, dup]))
                            }
                            None => e,
                        },
                    };
                    out.push_str(&format!("{cmd} {rest} -> {res}\n"));
                }
                "dlList" => {
                    use framework::orm::data_list::DataList;
                    let mut p: Vec<&str> = rest.split_whitespace().collect();
                    let mut l = DataList::create(p.remove(0));
                    let t: Vec<&str> = p.pop().unwrap_or("ids").split(':').collect();
                    for op in p {
                        let a: Vec<&str> = op.splitn(3, ':').collect();
                        l = match a[0] {
                            "sort" => l.sort_columns(&[(a[1].to_string(), a.get(2).copied().unwrap_or("ASC").to_string())]).map_err(|e| exception(&e))?,
                            "orderBy" => l.order_by(&format!("{}{}", a[1], a.get(2).map(|x| format!(":{x}")).unwrap_or_default()).replace('~', " ")),
                            "with" => {
                                let w: Vec<&str> = a[1].split('|').collect();
                                let fields: Vec<&str> = if w[2].is_empty() { vec![] } else { w[2].split(',').collect() };
                                l.with(w[0], DataList::create(w[1]), &fields, w.get(3) == Some(&"recursive"))
                            }
                            "where" => l.where_(&format!("{}{}", a[1], a.get(2).map(|x| format!(":{x}")).unwrap_or_default()).replace('~', " "), vec![]),
                            "sortStr" => {
                                let s = if a[1] == "null" { None } else { Some(format!("{}{}", a[1], a.get(2).map(|x| format!(":{x}")).unwrap_or_default()).replace('~', " ")) };
                                l.sort_string(s.as_deref()).map_err(|e| exception(&e))?
                            }
                            "removeFilterOn" => l.remove_filter_on(&format!("{}{}", a[1], a.get(2).map(|x| format!(":{x}")).unwrap_or_default()).replace('~', " ")).map_err(|e| exception(&e))?,
                            "selectField" => {
                                let (e, al) = a[1].split_once('|').map(|(e, al)| (e, Some(al))).unwrap_or((a[1], None));
                                l.select_field(&e.replace('~', " "), al.filter(|x| !x.is_empty()))
                            }
                            "useCache" => l.set_use_cache(true),
                            "allowColliding" => l.set_allow_colliding_field_statements(true),
                            "selectFromTable" => {
                                let (t, f) = a[1].split_once('|').unwrap_or((a[1], ""));
                                l.select_from_table(t, &f.split(',').map(str::to_string).collect::<Vec<_>>())
                            }
                            "reverse" => l.reverse(),
                            "limit" => l.limit_offset(a[1].parse().ok(), a.get(2).and_then(|o| o.parse().ok()).unwrap_or(0)),
                            "filter" => {
                                let mut l = l;
                                for (k, v) in args_of(a[1]) {
                                    // a relation path or a SearchFilter modifier: DataList::filter() through addFilter()
                                    l = if k.contains('.') || k.contains(':') { l.filter_by(&[(k.as_str(), v)]).map_err(|e| exception(&e))? } else { l.filter(&k, v) };
                                }
                                l
                            }
                            "exclude" => args_of(a[1]).into_iter().fold(l, |l, (k, v)| l.exclude(&k, v)),
                            "whereAny" => {
                                let preds: Vec<(&str, Vec<PhpValue>)> = a[1].split('|').map(|x| (x, vec![])).collect();
                                l.where_any(&preds)
                            }
                            "eagerLoad" => {
                                let chains: Vec<(&str, Option<framework::orm::data_list::EagerLoadCallback>)> = a[1].split('|').map(|c| (c, None)).collect();
                                l.eager_load(&chains).map_err(|e| exception(&e))?
                            }
                            "orGroup" | "andGroup" => {
                                let build = |mut g: framework::orm::data_list::DataQuerySubGroup| {
                                    for w in a[1].split('|') {
                                        g = match w.strip_prefix("any=") {
                                            Some(any) => g.where_any(&any.split(',').map(|x| (x, vec![])).collect::<Vec<_>>())?,
                                            None => g.where_(w, vec![])?,
                                        };
                                    }
                                    Ok(g)
                                };
                                let r = if a[0] == "orGroup" { l.disjunctive_group("WHERE", build) } else { l.conjunctive_group("WHERE", build) };
                                r.map_err(|e| exception(&e))?
                            }
                            _ => l,
                        };
                    }
                    let rec = |o: Option<DataObject>| o.map(|o| format!("#{}", o.id())).unwrap_or_else(|| "NULL".into());
                    let json = |v: Vec<PhpValue>| serde_json::Value::Array(v.iter().map(|x| match x {
                        PhpValue::Null => serde_json::Value::Null,
                        PhpValue::Int(i) => serde_json::Value::from(*i),
                        x => serde_json::Value::from(x.to_php_string()),
                    }).collect()).to_string();
                    let res = match t[0] {
                        // `sql`: the finalised SQL, whitespace collapsed
                        "sql" => {
                            let (sql, _) = l.get_finalised_query(None, ds.get_stage())?.sql();
                            sql.split_whitespace().collect::<Vec<_>>().join(" ")
                        }
                        "firstRow" | "lastRow" => {
                            let row = if t[0] == "firstRow" { l.first_row(ds)? } else { l.last_row(ds)? };
                            match row {
                                Some(r) => PhpValue::assoc(r.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()).json_encode(),
                                None => "NULL".into(),
                            }
                        }
                        "first" => rec(l.first(ds)?),
                        "last" => rec(l.last(ds)?),
                        "count" => l.count(ds)?.to_string(),
                        "column" => json(l.column(ds, t[1])?),
                        "columnUnique" => json(l.column_unique(ds, t[1])?),
                        "canFilterBy" => l.can_filter_by(t[1]).to_string(),
                        "find" => rec(l.find(ds, t[1], PhpValue::Str(t[2].into()))?),
                        "chunked" => {
                            let mut ids = vec![];
                            for o in l.chunked_fetch(ds, t[1].parse().unwrap_or(0)).map_err(|e| exception(&e))? {
                                ids.push(o?.id().to_string());
                            }
                            ids.join(",")
                        }
                        "eager" => {
                            let parts: Vec<&str> = t[1].split('.').collect();
                            let mut out = vec![];
                            for o in l.to_vec(ds)? {
                                out.push(eager_dump(ds, &o, &parts)?);
                            }
                            out.join(" ")
                        }
                        _ => l.ids(ds)?.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","),
                    };
                    out.push_str(&format!("{cmd} {rest} -> {res}\n"));
                }
                "dlAggregate" | "dlExists" | "dlByList" | "dlUnion" | "dlFilter" => {
                    use framework::orm::data_list::DataList;
                    let filtered = |class: &str, args: &str| args_of(args).into_iter().fold(DataList::create(class), |l, (k, v)| l.filter(&k, v));
                    let ids_of = |mut ids: Vec<i64>| {
                        ids.sort();
                        ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
                    };
                    let res = match cmd {
                        "dlFilter" => {
                            let p: Vec<&str> = rest.splitn(3, char::is_whitespace).collect();
                            let json: serde_json::Map<String, serde_json::Value> = serde_json::from_str(p.get(2).copied().unwrap_or("{}")).unwrap_or_default();
                            let filters: Vec<(&str, PhpValue)> = json.iter().map(|(k, v)| (k.as_str(), crate::filters_cli::to_php(v))).collect();
                            let l = DataList::create(p[1]);
                            let l = match p[0] {
                                "filterAny" => l.filter_any_by(&filters),
                                "exclude" => l.exclude_by(&filters),
                                "excludeAny" => l.exclude_any_by(&filters),
                                _ => l.filter_by(&filters),
                            }
                            .map_err(|e| exception(&e))?;
                            ids_of(l.ids(ds)?)
                        }
                        "dlAggregate" => {
                            let p: Vec<&str> = rest.splitn(4, char::is_whitespace).collect();
                            let l = filtered(p[1], p.get(3).copied().unwrap_or(""));
                            let v = match p[0] {
                                "max" => DataList::max(&l, ds, p[2])?,
                                "min" => DataList::min(&l, ds, p[2])?,
                                "avg" => l.avg(ds, p[2])?,
                                _ => l.sum(ds, p[2])?,
                            };
                            var_export(&PhpValue::Str(v.to_php_string()))
                        }
                        "dlExists" => {
                            let p: Vec<&str> = rest.splitn(2, char::is_whitespace).collect();
                            let e = filtered(p[0], p.get(1).copied().unwrap_or("")).exists(ds)?;
                            (if e { "true" } else { "false" }).to_string()
                        }
                        "dlByList" => {
                            let p: Vec<&str> = rest.splitn(6, char::is_whitespace).collect();
                            let other = filtered(p[2], p.get(5).copied().unwrap_or(""));
                            let l = DataList::create(p[1]);
                            let l = if p[0] == "exclude" { l.exclude_by_list(&other, p[3], p[4]) } else { l.filter_by_list(&other, p[3], p[4]) }
                                .map_err(|e| exception(&e))?;
                            ids_of(l.ids(ds)?)
                        }
                        _ => {
                            let p: Vec<&str> = rest.split_whitespace().collect();
                            let other = filtered(p[0], p[2]);
                            let l = filtered(p[0], p[1]).union(&other, p.get(3).copied()).map_err(|e| exception(&e))?;
                            ids_of(l.to_vec(ds)?.iter().map(|o| o.id()).collect())
                        }
                    };
                    out.push_str(&format!("{cmd} {rest} -> {res}\n"));
                }
                // ManyManyThroughList (LinkTracking, FileTracking), see tools/orm-php.php
                "through" => {
                    use framework::orm::data_object_schema::{data_object_many_many_through, DataObjectSchema};
                    use framework::orm::many_many_through_list::{ManyManyThroughList, ThroughItem};
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let rel = p.get(1).copied().unwrap_or("");
                    let Some(Some(o)) = objs.get(idx(p.first().copied().unwrap_or(""))) else { return Ok(()) };
                    let Some(t) = data_object_many_many_through().into_iter().find(|t| t.name == rel) else {
                        out.push_str(&format!("through {rest} -> unknown relation\n"));
                        return Ok(());
                    };
                    let l = ManyManyThroughList::for_owner(o, &DataObjectSchema::has_one_component(t.through, t.to).unwrap_or_default(), t.through, t.from, t.to);
                    let int = |i: usize| p.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                    let res: Result<String, framework::orm::data_object::OrmError> = (|| {
                        Ok(match p.get(2).copied().unwrap_or("") {
                            "ids" => {
                                let mut ids = l.data_list().ids(ds)?;
                                ids.sort();
                                ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
                            }
                            "join" => {
                                let mut items = l.items_with_join(ds, ds.get_stage())?;
                                items.sort_by_key(|(i, _)| i.id());
                                items
                                    .iter()
                                    .map(|(i, j)| {
                                        let mut m: Vec<(String, PhpValue)> = j.to_map().into_iter().filter(|(k, _)| k != "LastEdited" && k != "Created").collect();
                                        m.sort_by(|a, b| a.0.cmp(&b.0));
                                        let map = PhpValue::assoc(m.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
                                        format!("{}:{}#{}{}", i.id(), j.class(), j.id(), map.json_encode())
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            }
                            "info" => {
                                let extra = l.get_extra_fields();
                                // Config::get($joinClass, 'db'): an empty array for the link classes
                                let extra = if extra.is_empty() { PhpValue::list(vec![]) } else { PhpValue::assoc(extra.iter().map(|(k, v)| (k.as_str(), PhpValue::Str(v.clone()))).collect()) };
                                let fid = match l.get_foreign_id() {
                                    Some(framework::orm::relation_list::ForeignId::One(i)) => PhpValue::Int(*i),
                                    Some(framework::orm::relation_list::ForeignId::Many(v)) => PhpValue::list(v.iter().map(|i| PhpValue::Int(*i)).collect()),
                                    None => PhpValue::Null,
                                };
                                PhpValue::list(vec![extra, PhpValue::Str(l.get_join_table()), PhpValue::Str("SilverStripe\\ORM\\ManyManyThroughList".into()), fid]).json_encode()
                            }
                            "add" => {
                                l.add_with_extra_fields(ds, int(3), &args_of(&p.get(4..).map(|x| x.join(" ")).unwrap_or_default()))?;
                                "ok".into()
                            }
                            "addObj" => {
                                let Some(mut i) = DataObject::get_by_id(ds, p.get(3).copied().unwrap_or(""), int(4))? else { return Ok("no record".into()) };
                                l.add_item(ds, ThroughItem::Record(&mut i), &[])?;
                                match i.get_join() {
                                    Some(j) => format!("{}#{}", j.class(), j.id()),
                                    None => "none".into(),
                                }
                            }
                            "remove" => {
                                l.remove_by_id(ds, int(3))?;
                                "ok".into()
                            }
                            "removeObj" => {
                                let Some(i) = DataObject::get_by_id(ds, p.get(3).copied().unwrap_or(""), int(4))? else { return Ok("no record".into()) };
                                l.remove(ds, &i)?;
                                "ok".into()
                            }
                            "removeAll" => {
                                l.remove_all(ds)?;
                                "ok".into()
                            }
                            _ => "unknown op".into(),
                        })
                    })();
                    let r = match res {
                        Ok(r) => r,
                        Err(e) => format!("{}: {}", e.class, e.message),
                    };
                    out.push_str(&format!("through {rest} -> {r}\n"));
                }
                "listAdd" | "listRemove" | "listRemoveAll" | "listIDs" => {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let rel = p.get(1).copied().unwrap_or("");
                    let id: i64 = p.get(2).and_then(|i| i.parse().ok()).unwrap_or(0);
                    // a record without an ID: its UnsavedRelationList
                    if let Some(Some(o)) = objs.get_mut(idx(p.first().copied().unwrap_or(""))) {
                        if let Some(l) = o.unsaved_relation(rel) {
                            match cmd {
                                "listAdd" => l.add(UnsavedItem::Id(id), None)?,
                                "listRemoveAll" => l.remove_all(),
                                "listIDs" => {
                                    let mut ids: Vec<i64> = l.column(ds, "ID")?.iter().map(|v| v.to_int()).collect();
                                    ids.sort();
                                    let ids: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
                                    out.push_str(&format!("{cmd} {rest} -> {}\n", ids.join(",")));
                                    return Ok(());
                                }
                                _ => {}
                            }
                            out.push_str(&format!("{cmd} {rest}\n"));
                            return Ok(());
                        }
                    }
                    if let Some(Some(o)) = objs.get(idx(p.first().copied().unwrap_or(""))) {
                        // a many_many `through` list: its DataList with the ManyManyThroughQueryManipulator
                        if cmd == "listIDs" && rel == "LinkTracking" {
                            let mut ids = cms::model::site_tree_link_tracking::link_tracking(o).data_list().ids(ds)?;
                            ids.sort();
                            let ids: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
                            out.push_str(&format!("{cmd} {rest} -> {}\n", ids.join(",")));
                            return Ok(());
                        }
                        if let Some(l) = HasManyList::for_relation(o, rel) {
                            match cmd {
                                "listAdd" => l.add_by_id(ds, id)?,
                                "listRemove" => l.remove_by_id(ds, id)?,
                                "listRemoveAll" => l.remove_all(ds)?,
                                _ => {
                                    let mut ids = l.column_ids(ds)?;
                                    ids.sort();
                                    let ids: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
                                    out.push_str(&format!("{cmd} {rest} -> {}\n", ids.join(",")));
                                    return Ok(());
                                }
                            }
                        } else if let Some(l) = ManyManyList::for_relation(o, rel) {
                            match cmd {
                                "listAdd" => l.add(ds, id)?,
                                "listRemove" => l.remove_by_id(ds, id)?,
                                "listRemoveAll" => l.remove_all(ds)?,
                                _ => {
                                    let mut ids = l.column_ids(ds)?;
                                    ids.sort();
                                    let ids: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
                                    out.push_str(&format!("{cmd} {rest} -> {}\n", ids.join(",")));
                                    return Ok(());
                                }
                            }
                        }
                        out.push_str(&format!("{cmd} {rest}\n"));
                    }
                }
                "currentSiteConfig" => {
                    let sc = siteconfig::SiteConfig::current_site_config(ds, &lang())?;
                    objs.push(DataObject::get_by_id(ds, siteconfig::site_config::CLASS, sc.id)?);
                    out.push_str(&format!("${} = currentSiteConfig -> {}\n", objs.len(), sc.id));
                }
                "can" => {
                    use framework::security::inherited_permissions::DefaultPermissionChecker;
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let (n, method) = (p.first().copied().unwrap_or(""), p.get(1).copied().unwrap_or(""));
                    let member = framework::security::Member::by_id(ds, p.get(2).and_then(|m| m.parse().ok()).unwrap_or(0));
                    let m = member.as_ref();
                    let r = if n == "root" {
                        let root = siteconfig::SiteConfigPagePermissions::new(ds);
                        match method {
                            "canView" => Some(root.can_view(m)),
                            "canEdit" => Some(root.can_edit(m)),
                            "canDelete" => Some(root.can_delete(m)),
                            "canCreate" => Some(root.can_create(m)),
                            _ => None,
                        }
                    } else {
                        match objs.get(idx(n)) {
                            Some(Some(o)) if o.class() == siteconfig::site_config::CLASS => {
                                let sc = siteconfig::SiteConfig::from_object(o);
                                match method {
                                    "canView" => Some(sc.can_view(m)),
                                    "canEdit" => Some(sc.can_edit(m)),
                                    "canDelete" => Some(sc.can_delete(m)),
                                    "canViewPages" => Some(sc.can_view_pages(ds, m)),
                                    "canEditPages" => Some(sc.can_edit_pages(ds, m)),
                                    "canCreateTopLevel" => Some(sc.can_create_top_level(ds, m)),
                                    _ => None,
                                }
                            }
                            Some(Some(o)) if o.class() == errorpage::error_page::CLASS && method == "canAddChildren" => {
                                Some(errorpage::error_page::ErrorPage::can_add_children())
                            }
                            _ => None,
                        }
                    };
                    match r {
                        Some(b) => out.push_str(&format!("can {rest} -> {b}\n")),
                        None => out.push_str(&format!("? {line}\n")),
                    }
                }
                "errorContent" => {
                    let c = errorpage::error_page::ErrorPage::get_content_for_errorcode(&ds.base_path, rest.trim().parse().unwrap_or(0));
                    let desc = c.map(|c| format!("{} {}", c.len(), framework::security::sha1_hex(&c))).unwrap_or_else(|| "NULL".into());
                    out.push_str(&format!("errorContent {rest} -> {desc}\n"));
                }
                "generatedContent" => {
                    let (path, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                    assets::flysystem::generated_assets::GeneratedAssets::new(&ds.base_path).set_content(path, text.trim_start());
                    out.push_str(&format!("generatedContent {path}\n"));
                }
                "tinymceFlush" => {
                    htmleditor_tinymce::tiny_mce_combined_generator::TinyMCECombinedGenerator::flush(&ds.base_path);
                    out.push_str("tinymceFlush\n");
                }
                "tinymceFolder" => {
                    use framework::forms::html_editor::html_editor_config::HTMLEditorConfig;
                    let c = htmleditor_tinymce::tiny_mce_config::TinyMCEConfig::new();
                    c.set_folder_name(ds, rest);
                    out.push_str(&format!("tinymceFolder {rest} -> {}\n", var_export(&c.get_option("upload_folder_id"))));
                }
                "i18nEntities" if rest == htmleditor_tinymce::tiny_mce_config::TINY_MCE_CONFIG => {
                    for (k, v) in htmleditor_tinymce::tiny_mce_config::TinyMCEConfig::provide_i18n_entities() {
                        out.push_str(&format!("  {k} | {v}\n"));
                    }
                }
                "permissions" if rest == siteconfig::site_config::CLASS => {
                    for p in siteconfig::SiteConfig::provide_permissions(&lang()) {
                        out.push_str(&format!(
                            "  {} | {} | {} | {} | {}\n",
                            p.code,
                            p.name,
                            p.category.unwrap_or_default(),
                            p.help.unwrap_or_default(),
                            p.sort
                        ));
                    }
                }
                "addObject" | "removeObject" => {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let other = objs.get(idx(p.get(1).copied().unwrap_or(""))).cloned().flatten();
                    if let (Some(Some(cs)), Some(o)) = (objs.get_mut(idx(p.first().copied().unwrap_or(""))), other) {
                        if cmd == "addObject" {
                            ChangeSet::add_object(ds, cs, &o)?;
                        } else {
                            ChangeSet::remove_object(ds, cs, &o)?;
                        }
                        out.push_str(&format!("{cmd} {rest}\n"));
                    }
                }
                "csPublish" => {
                    if let Some(Some(cs)) = objs.get_mut(idx(rest)) {
                        let r = ChangeSet::publish(ds, cs, false)?;
                        out.push_str(&format!("{cmd} {rest} -> {r}\n"));
                    }
                }
                "sync" => {
                    if let Some(Some(cs)) = objs.get_mut(idx(rest)) {
                        ChangeSet::sync(ds, cs)?;
                        out.push_str(&format!("{cmd} {rest}\n"));
                    }
                }
                "dupdate" => {
                    let (n, a) = rest.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((rest, ""));
                    if let Some(Some(o)) = objs.get_mut(idx(n)) {
                        o.update(ds, &args_of(a))?;
                        out.push_str(&format!("{cmd} {rest} -> {}#{}\n", o.class(), o.id()));
                    }
                }
                "getOne" => {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let f = match p.get(1).copied().unwrap_or("-") { "-" => String::new(), x => x.replace('~', " ") };
                    let so = match p.get(2).copied().unwrap_or("-") { "-" => Some(String::new()), "null" => None, x => Some(x.replace('~', " ")) };
                    let r = match DataObject::get_one(ds, p[0], &f, p.get(3).copied() != Some("nocache"), so.as_deref()) {
                        Ok(Some(o)) => format!("{}#{}", o.class(), o.id()),
                        Ok(None) => "NULL".into(),
                        Err(e) => format!("{}: {}", e.class, e.message),
                    };
                    out.push_str(&format!("{cmd} {rest} -> {r}\n"));
                }
                "deleteById" => {
                    let (c, i) = rest.split_once(char::is_whitespace).unwrap_or((rest, "0"));
                    DataObject::delete_by_id(ds, c, i.trim().parse().unwrap_or(0))?;
                    out.push_str(&format!("{cmd} {rest}\n"));
                }
                // `dcall $n method arg…` of tools/orm-php.php
                "dcall" => {
                    use framework::orm::data_object::RelValue;
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    let (n, m) = (idx(p[0]), p.get(1).copied().unwrap_or(""));
                    let args: Vec<String> = p.iter().skip(2).map(|a| a.replace('~', " ")).collect();
                    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
                    let pairs = |l: Vec<(String, String)>| PhpValue::assoc(l.iter().map(|(k, v)| (k.as_str(), PhpValue::str(v.clone()))).collect());
                    let rel = |r: RelValue| match r {
                        RelValue::Record(o) => format!("{}#{}", o.class(), o.id()),
                        RelValue::Field(f) => format!("SilverStripe\\ORM\\FieldType\\DB{}:{}", format!("{:?}", f.class).split('(').next().unwrap_or_default(), var_export(&f.value)),
                        RelValue::List(l, class) => match l.ids(ds) {
                            Ok(ids) => format!("{}[{}]", class, ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")),
                            Err(e) => format!("{}: {}", e.class, e.message),
                        },
                        RelValue::Value(v) => var_export(&v),
                    };
                    let json = |v: PhpValue| if matches!(&v, PhpValue::Array(a) if a.is_empty()) { "[]".to_string() } else { v.json_encode() };
                    let Some(Some(o)) = objs.get(n).cloned() else { return Ok(()) };
                    let res: Result<String, framework::orm::data_object::OrmError> = (|| {
                        Ok(match m {
                            "hasOne" => json(pairs(DataObject::has_one_of(o.class()))),
                            "hasMany" => json(pairs(DataObject::has_many_of(o.class(), arg(0) != "false"))),
                            "belongsTo" => json(pairs(DataObject::belongs_to_of(o.class(), arg(0) != "false"))),
                            "manyMany" => {
                                let l = DataObject::many_many_of(o.class());
                                json(PhpValue::assoc(l.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()))
                            }
                            "getRelationType" => var_export(&o.get_relation_type(&arg(0)).map(PhpValue::str).unwrap_or(PhpValue::Null)),
                            "getReverseAssociation" => var_export(&o.get_reverse_association(&arg(0)).map(PhpValue::Str).unwrap_or(PhpValue::Bool(false))),
                            "getClassAncestry" => {
                                let a: Vec<(String, String)> = o.get_class_ancestry().into_iter().map(|c| (c.to_lowercase(), c)).collect();
                                json(pairs(a))
                            }
                            "hasDatabaseField" => o.has_database_field(&arg(0)).to_string(),
                            "singular_name" => var_export(&PhpValue::Str(o.singular_name())),
                            "plural_name" => var_export(&PhpValue::Str(o.plural_name())),
                            "i18n_singular_name" => var_export(&PhpValue::Str(o.i18n_singular_name())),
                            "i18n_plural_name" => var_export(&PhpValue::Str(o.i18n_plural_name())),
                            "i18n_pluralise" => var_export(&PhpValue::Str(o.i18n_pluralise(arg(0).parse().unwrap_or(0)))),
                            "getObsoleteClassName" => var_export(&o.get_obsolete_class_name()),
                            "getClassName" => var_export(&PhpValue::Str(o.get_class_name())),
                            "getGeneralSearchFieldName" => var_export(&PhpValue::Str(o.get_general_search_field_name())),
                            "database_extensions" => match DataObject::database_extensions(&arg(0)) {
                                None => "false".into(),
                                Some(v) => format!("{v:?}"),
                            },
                            "relObject" => rel(o.rel_object(ds, &arg(0))?),
                            "relField" => rel(o.rel_field(ds, &arg(0))?),
                            "getUniqueKey" => var_export(&PhpValue::Str(o.get_unique_key(ds))),
                            "setComponent" => {
                                let mut item = if arg(1) == "null" { None } else { objs.get(idx(&arg(1))).cloned().flatten() };
                                let mut me = o.clone();
                                me.set_component(ds, &arg(0), item.as_mut())?;
                                if let Some(it) = item {
                                    objs[idx(&arg(1))] = Some(it);
                                }
                                objs[n] = Some(me);
                                format!("{}#{}", o.class(), o.id())
                            }
                            "setClassName" => {
                                let mut me = o.clone();
                                me.set_class_name(&arg(0));
                                let r = format!("{}#{}", me.class(), me.id());
                                objs[n] = Some(me);
                                r
                            }
                            "newClassInstance" => {
                                let ni = o.new_class_instance(ds, &arg(0))?;
                                let r = format!("{}#{}", ni.class(), ni.id());
                                objs.push(Some(ni));
                                r
                            }
                            "merge" => {
                                let right = objs.get(idx(&arg(0))).cloned().flatten().ok_or_else(|| exception("no object"))?;
                                let mut me = o.clone();
                                let prio = if args.len() > 1 { arg(1) } else { "right".into() };
                                let r = me.merge(ds, &right, &prio, arg(2) != "false", arg(3) == "true");
                                objs[n] = Some(me);
                                match r? {
                                    Ok(b) => b.to_string(),
                                    Err(w) => format!("\nWarning: {w}\nfalse"),
                                }
                            }
                            "getComponents" | "getManyManyComponents" => {
                                let mut me = o.clone();
                                let id = (!arg(1).is_empty() && arg(1) != "null").then(|| arg(1).parse::<i64>().unwrap_or(0));
                                let c = if m == "getComponents" { me.get_components(&arg(0), id)? } else { me.get_many_many_components(&arg(0), id)? };
                                let ids = c.ids(ds)?;
                                format!("{}[{}]", c.php_class(), ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","))
                            }
                            "isEmpty" => o.is_empty().to_string(),
                            "hasValue" => o.has_value(&arg(0)).to_string(),
                            "getSourceQueryParams" => match o.get_source_query_params() {
                                Some(p) => json(PhpValue::assoc(p.iter().map(|(k, v)| (k.as_str(), PhpValue::Str(v.clone()))).collect())),
                                None => "NULL".into(),
                            },
                            "getSourceQueryParam" => o.get_source_query_param(&arg(0)).map(|v| var_export(&PhpValue::Str(v.into()))).unwrap_or_else(|| "NULL".into()),
                            "getJoin" => o.get_join().map(|j| format!("{}#{}", j.class(), j.id())).unwrap_or_else(|| "NULL".into()),
                            "setJoin" => {
                                let join = objs.get(idx(&arg(0))).cloned().flatten();
                                let alias = arg(1);
                                let mut me = o.clone();
                                match join {
                                    Some(j) => {
                                        me.set_join(j, Some(alias.as_str()).filter(|a| !a.is_empty() && *a != "null"))?;
                                        let out = format!("{}#{}", me.class(), me.id());
                                        objs[n] = Some(me);
                                        out
                                    }
                                    None => "NULL".into(),
                                }
                            }
                            "toMap" => {
                                let m = o.to_map();
                                json(PhpValue::assoc(m.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()))
                            }
                            "inferReciprocalComponent" => match o.infer_reciprocal_component(ds, &arg(0), &arg(1))? {
                                Some(r) => rel(r),
                                None => "NULL".into(),
                            },
                            _ => format!("? {m}"),
                        })
                    })();
                    let res = res.unwrap_or_else(|e| format!("{}: {}", e.class, e.message));
                    out.push_str(&format!("{cmd} {rest} -> {res}\n"));
                }
                "call" => {
                    let (n, m) = rest.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((rest, ""));
                    if let (Some(Some(o)), "CMSEditLink") = (objs.get(idx(n)), m) {
                        if o.class() == siteconfig::site_config::CLASS {
                            out.push_str(&format!("call {rest} -> {}\n", var_export(&PhpValue::Str(siteconfig::SiteConfig::cms_edit_link()))));
                            return Ok(());
                        }
                    }
                    if let Some(Some(o)) = objs.get_mut(idx(n)) {
                        let r = call(ds, o, m, &i18n)?;
                        out.push_str(&format!("{cmd} {rest} -> {}\n", var_export(&r)));
                    }
                }
                _ => out.push_str(&format!("? {line}\n")),
            }
            Ok(())
        })();
        if let Err(e) = res {
            out.push_str(&format!("error {e}\n"));
        }
    }
    out
}
