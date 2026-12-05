//! `ss-rust connect-cases`: the ORM\Connect script of tools/connect-cases.txt (DB, MySQLDatabase,
//! MySQLiConnector, MySQLQuery/MySQLStatement, MySQLSchemaManager), the Rust side of
//! tools/connect-compare.sh (reference: tools/connect-php.php).

use std::rc::Rc;

use framework::dev::debug::var_export;
use framework::orm::connect::database::{Database, SortValue};
use framework::orm::connect::database_exception::DatabaseException;
use framework::orm::connect::db_schema_manager::{DBSchemaManager, IndexSpec};
use framework::orm::connect::my_sql_database::MySQLDatabase;
use framework::orm::connect::query::Query;
use framework::orm::db::{DatabaseConfig, DB};
use framework::php_serialize::{Key, PhpValue};

/// `i:5`, `f:1.5`, `b:1`, `n:`, `s:text`, else text
fn param(s: &str) -> PhpValue {
    if let Some((t, v)) = s.split_once(':') {
        match t {
            "i" => return PhpValue::Int(v.trim().parse().unwrap_or(0)),
            "f" => return PhpValue::Float(v.trim().parse().unwrap_or(0.0)),
            "b" => return PhpValue::Bool(!v.is_empty() && v != "0"),
            "n" => return PhpValue::Null,
            "s" => return PhpValue::Str(v.into()),
            _ => {}
        }
    }
    PhpValue::Str(s.into())
}

fn ex(v: &PhpValue) -> String {
    var_export(v)
}

fn exb(b: bool) -> String {
    ex(&PhpValue::Bool(b))
}

fn exs(s: &str) -> String {
    ex(&PhpValue::Str(s.into()))
}

fn record_value(r: &[(String, PhpValue)]) -> PhpValue {
    PhpValue::Array(r.iter().map(|(k, v)| (Key::Str(k.clone()), v.clone())).collect())
}

/// `get_class($e) . ": " . $e->getMessage()` of an error string
fn error(e: &str) -> String {
    match DatabaseException::parse(e) {
        Some(x) => format!("  error {}: {}\n", x.class, x.message),
        None => format!("  error {e}\n"),
    }
}

fn rows(q: Option<Box<dyn Query>>) -> String {
    let Some(mut q) = q else {
        return "  (null)\n".into();
    };
    let mut out = format!("  numRecords: {}\n", q.num_records().map(|n| n.to_string()).unwrap_or_else(|| "NULL".into()));
    match q.get_iterator() {
        Ok(rs) => {
            for (i, r) in rs.iter().enumerate() {
                let cells: Vec<String> = r.iter().map(|(k, v)| format!("{k}={}", ex(v))).collect();
                out.push_str(&format!("  {i}: {}\n", cells.join(", ")));
            }
        }
        Err(e) => out.push_str(&error(&e)),
    }
    out
}

fn index_spec(s: &str) -> IndexSpec {
    let (ty, cols) = s.trim_end_matches(')').split_once('(').unwrap_or((s, ""));
    IndexSpec { ty: ty.into(), columns: cols.split(',').map(String::from).collect() }
}

fn index_json(name: &str, spec: &IndexSpec) -> String {
    let cols: Vec<String> = spec.columns.iter().enumerate().map(|(i, c)| format!("\"{}\":{}", i + 1, serde_json::to_string(c).unwrap())).collect();
    format!("{{\"name\":{},\"columns\":{{{}}},\"type\":{}}}", serde_json::to_string(name).unwrap(), cols.join(","), serde_json::to_string(&spec.ty).unwrap())
}

fn spec_list(l: &[(String, String)]) -> String {
    l.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
}

fn schema<R: Default>(db: &MySQLDatabase, f: impl FnOnce(&mut dyn DBSchemaManager) -> R) -> R {
    let mut sm = db.schema_manager();
    f(&mut sm)
}

pub fn run(config: DatabaseConfig, script: &str) -> String {
    let config = &config;
    let db = MySQLDatabase::create();
    let conn: Rc<dyn Database> = db.clone();
    DB::set_conn(conn.clone(), "primary");
    let mut out = String::new();
    if let Err(e) = conn.connect(config) {
        out.push_str(&error(&e));
        return out;
    }
    for line in script.trim().lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let line_t = line.trim();
        let (cmd, rest) = line_t.split_once(char::is_whitespace).map(|(c, r)| (c, r.trim_start())).unwrap_or((line_t, ""));
        let a: Vec<&str> = if rest.is_empty() { vec![] } else { rest.split(" | ").collect() };
        let arg = |i: usize| a.get(i).copied().unwrap_or("");
        let params = || a.iter().skip(1).map(|s| param(s)).collect::<Vec<_>>();
        let truthy = |s: &str| !s.is_empty() && s != "0";
        out.push_str(&format!("> {line}\n"));
        let r: Result<String, String> = (|| {
            Ok(match cmd {
                "query" => rows(DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?),
                "query0" => rows(DB::query(arg(0), 0)?),
                "prepared" => rows(DB::prepared_query(arg(0), &params(), framework::dev::debug_view::E_USER_ERROR)?),
                "value" => {
                    let mut q = DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                    format!("  {}\n", ex(&q.value()?.unwrap_or(PhpValue::Null)))
                }
                "column" => {
                    let mut q = DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                    let col = a.get(1).copied();
                    let v = q.column(col)?;
                    format!("  {}\n", ex(&PhpValue::Array(v.into_iter().enumerate().map(|(i, v)| (Key::Int(i as i64), v)).collect())))
                }
                "map" => {
                    let mut q = DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                    format!("  {}\n", ex(&q.map()?))
                }
                "keyedColumn" => {
                    let mut q = DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                    format!("  {}\n", ex(&q.keyed_column()?))
                }
                "record" => {
                    let mut q = DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                    format!("  {}\n", ex(&q.record()?.map(|r| record_value(&r)).unwrap_or(PhpValue::Null)))
                }
                "rewind" => {
                    let mut q = DB::query(arg(0), framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                    let mut s = String::new();
                    if let Some(r) = q.fetch()? {
                        s.push_str(&format!("  first {}\n", ex(&record_value(&r))));
                    }
                    if let Some(r) = q.fetch()? {
                        s.push_str(&format!("  again {}\n", ex(&record_value(&r))));
                    }
                    s
                }
                "inline" => format!("  {}\n", DB::inline_parameters(arg(0), &params())),
                "placeholders" => {
                    let n: usize = arg(0).parse().unwrap_or(0);
                    format!("  {}\n", DB::placeholders_join(&PhpValue::Int(n as i64), ", ").map(|s| exs(&s)).unwrap_or_else(|| "NULL".into()))
                }
                "placeholdersJoin" => {
                    let input = PhpValue::Array(a.iter().skip(1).enumerate().map(|(i, s)| (Key::Int(i as i64), PhpValue::Str((*s).into()))).collect());
                    format!("  {}\n", DB::placeholders_join(&input, arg(0)).map(|s| exs(&s)).unwrap_or_else(|| "NULL".into()))
                }
                "escape" => format!("  {}\n", exs(&conn.escape_string(arg(0))?)),
                "quote" => format!("  {}\n", exs(&conn.quote_string(arg(0))?)),
                "ident" => format!("  {}\n", exs(&conn.escape_identifier(arg(0), a.get(1).copied().unwrap_or(".")))),
                "nullCheck" => format!("  {}\n", exs(&conn.null_check_clause(arg(0), truthy(arg(1))))),
                "nullSafe" => format!("  {}\n", exs(&conn.null_safe_equals_clause(arg(0), arg(1)))),
                "comparison" => {
                    let cs = if arg(4) == "null" { None } else { Some(truthy(arg(4))) };
                    format!("  {}\n", exs(&conn.comparison_clause(arg(0), arg(1), truthy(arg(2)), truthy(arg(3)), cs, truthy(arg(5)))))
                }
                "formattedDatetime" => format!("  {}\n", exs(&conn.formatted_datetime_clause(arg(0), arg(1)))),
                "interval" => format!("  {}\n", exs(&conn.datetime_interval_clause(arg(0), arg(1)))),
                "difference" => format!("  {}\n", exs(&conn.datetime_difference_clause(arg(0), arg(1)))),
                "concat" => format!("  {}\n", exs(&conn.concat_operator())),
                "now" => format!("  {}\n", exs(&conn.now())),
                "random" => format!("  {}\n", exs(&conn.random())),
                "sortByField" => {
                    let values: Vec<SortValue> = params()
                        .into_iter()
                        .map(|p| match p {
                            PhpValue::Int(i) => SortValue::Int(i),
                            other => SortValue::Str(other.to_php_string()),
                        })
                        .collect();
                    format!("  {}\n", exs(&conn.sort_by_field(arg(0), &values)))
                }
                "version" => {
                    let v = conn.get_version()?;
                    let ok = regex::Regex::new(r"^\d+\.\d+").unwrap().is_match(&v);
                    format!("  {}\n", exb(ok))
                }
                "server" => format!("  {}\n", exs(&conn.get_database_server())),
                "supports" => format!(
                    "  collations={} timezone={} cte={} cteRecursive={} transactions={} savepoints={} locks={} modeRO={} modeX={}\n",
                    exb(conn.supports_collations()),
                    exb(conn.supports_timezone_override()),
                    exb(conn.supports_cte_queries(false)?),
                    exb(conn.supports_cte_queries(true)?),
                    exb(conn.supports_transactions()),
                    exb(conn.supports_savepoints()),
                    exb(conn.supports_locks()),
                    exb(conn.supports_transaction_mode("READ ONLY")),
                    exb(conn.supports_transaction_mode("X")),
                ),
                "searchEngineClass" => format!("  {}\n", conn.class()),
                "affected" => format!("  {}\n", DB::affected_rows()?),
                "generatedID" => format!("  {}\n", DB::get_generated_id(arg(0))?),
                "isActive" => format!("  {}\n", exb(DB::is_active()?)),
                "selected" => format!("  {}\n", conn.get_selected_database()?.map(|s| exs(&s)).unwrap_or_else(|| "NULL".into())),
                "databaseExists" => format!("  {}\n", exb(conn.database_exists(arg(0))?)),
                "databaseListHas" => format!("  {}\n", exb(conn.database_list()?.iter().any(|d| d == arg(0)))),
                "tstart" => {
                    conn.transaction_start(a.first().copied(), a.get(1).copied())?;
                    "  NULL\n".into()
                }
                "tsave" => {
                    conn.transaction_savepoint(arg(0))?;
                    "  NULL\n".into()
                }
                "trollback" => format!("  {}\n", conn.transaction_rollback(a.first().copied())?.map(exb).unwrap_or_else(|| "NULL".into())),
                "tend" => format!("  {}\n", conn.transaction_end()?.map(exb).unwrap_or_else(|| "NULL".into())),
                "tdepth" => format!("  {}\n", conn.transaction_depth()),
                "canLock" => format!("  {}\n", exb(conn.can_lock(arg(0))?)),
                "getLock" => format!("  {}\n", exb(conn.get_lock(arg(0), a.get(1).and_then(|s| s.parse().ok()).unwrap_or(5))?)),
                "releaseLock" => format!("  {}\n", exb(conn.release_lock(arg(0))?)),
                "clearTable" => {
                    conn.clear_table(arg(0))?;
                    "  ok\n".into()
                }
                "createTable" => {
                    let mut fields = vec![];
                    let mut indexes = vec![];
                    for f in a.iter().skip(1) {
                        let (k, v) = f.split_once('=').unwrap_or((f, ""));
                        if let Some(name) = k.strip_prefix('@') {
                            indexes.push((name.to_string(), index_spec(v)));
                        } else {
                            fields.push((k.to_string(), v.to_string()));
                        }
                    }
                    schema(&db, |sm| sm.create_table(arg(0), &fields, &indexes, None));
                    format!("  {}\n", exs(arg(0)))
                }
                "tableList" => format!("  {}\n", spec_list(&schema(&db, |sm| sm.table_list()))),
                "hasTable" => format!("  {}\n", exb(schema(&db, |sm| sm.has_table(arg(0))))),
                "hasField" => format!("  {}\n", exb(schema(&db, |sm| sm.has_field(arg(0), arg(1))))),
                "fieldList" => format!("  {}\n", spec_list(&schema(&db, |sm| sm.field_list(arg(0))))),
                "indexList" => {
                    let l = schema(&db, |sm| sm.index_list(arg(0)));
                    format!("  {}\n", l.iter().map(|(k, v)| format!("{k}={}", index_json(k, v))).collect::<Vec<_>>().join("; "))
                }
                "createField" => {
                    schema(&db, |sm| sm.create_field(arg(0), arg(1), arg(2)));
                    "  ok\n".into()
                }
                "alterField" => {
                    schema(&db, |sm| sm.alter_field(arg(0), arg(1), arg(2)));
                    "  ok\n".into()
                }
                "renameField" => {
                    schema(&db, |sm| sm.rename_field(arg(0), arg(1), arg(2)));
                    "  ok\n".into()
                }
                "renameTable" => {
                    schema(&db, |sm| sm.rename_table(arg(0), arg(1)));
                    "  ok\n".into()
                }
                "createIndex" => {
                    let spec = index_spec(arg(2));
                    schema(&db, |sm| sm.create_index(arg(0), arg(1), &spec));
                    "  ok\n".into()
                }
                "checkAndRepair" => format!("  {}\n", exb(schema(&db, |sm| sm.check_and_repair_table(arg(0))))),
                "enumValues" => {
                    let v = db.schema_manager().enum_values_for_field(arg(0), arg(1));
                    format!("  {}\n", ex(&PhpValue::Array(v.into_iter().enumerate().map(|(i, s)| (Key::Int(i as i64), PhpValue::Str(s))).collect())))
                }
                "dbDataType" => format!("  {}\n", exs(&schema(&db, |sm| sm.db_data_type(arg(0))))),
                "idColumn" => format!("  {}\n", exs(&schema(&db, |sm| sm.id_column(truthy(arg(0)), a.get(1).is_none_or(|s| truthy(s)))))),
                "sslConnect" => {
                    let d = "/usr/local/var/mysql/";
                    let mut p = config.clone();
                    if arg(0) != "keycert" {
                        p.push(("ssl_ca".into(), PhpValue::Str(format!("{d}ca.pem"))));
                    }
                    if arg(0) != "ca" {
                        p.push(("ssl_key".into(), PhpValue::Str(format!("{d}client-key.pem"))));
                        p.push(("ssl_cert".into(), PhpValue::Str(format!("{d}client-cert.pem"))));
                    }
                    framework::core::environment::Environment::set_env("SS_DATABASE_FLAGS", PhpValue::Str(arg(1).into()));
                    let r = (|| -> Result<String, String> {
                        let c = DB::connect(p, "ssl")?;
                        let v = |sql: &str| -> Result<String, String> {
                            let mut q = c.query(sql, framework::dev::debug_view::E_USER_ERROR)?.ok_or("no query")?;
                            Ok(q.record()?.and_then(|r| r.into_iter().find(|(k, _)| k == "Value").map(|(_, v)| v.to_php_string())).unwrap_or_default())
                        };
                        Ok(format!("  {} {}\n", v("SHOW STATUS LIKE 'Ssl_version'")?, v("SHOW STATUS LIKE 'Ssl_cipher'")?))
                    })();
                    framework::core::environment::Environment::set_env("SS_DATABASE_FLAGS", PhpValue::Str(String::new()));
                    r?
                }
                _ => format!("  ? {cmd}\n"),
            })
        })();
        match r {
            Ok(s) => out.push_str(&s),
            Err(e) => out.push_str(&error(&e)),
        }
    }
    out
}
