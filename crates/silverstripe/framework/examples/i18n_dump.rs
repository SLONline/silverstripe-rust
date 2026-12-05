//! Diagnostics of i18nTextCollector (reads only): the same JSON as tools/i18n-dump.php – modules,
//! per file the results of collectFromORM / collectFromCode / collectFromEntityProviders /
//! collectFromTemplate, getEntitiesByModule() and resolveDuplicateConflicts().
//! Usage: SS_BASE_PATH=… cargo run --release --example i18n_dump > out/i18n/rs.json

use serde_json::{json, Map, Value};
use silverstripe_framework::i18n::text_collection::i18n_text_collector::I18nTextCollector;

fn main() {
    let mut c = I18nTextCollector::new(None);
    let base = c.base_path.clone();
    let mut modules = vec![];
    let mut files = Map::new();
    for (key, module) in c.get_modules_and_themes() {
        modules.push(json!({"key": key, "name": module.get_name(), "path": module.relative_path}));
        for file in c.get_file_list_for_module(&module) {
            let rel = file.strip_prefix(&base).unwrap().to_string_lossy().to_string();
            let content = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
            let mut entry = Map::new();
            entry.insert("module".into(), Value::String(key.clone()));
            if rel.ends_with(".php") {
                entry.insert("orm".into(), Value::Object(c.collect_from_orm(&file)));
                entry.insert("code".into(), Value::Object(c.collect_from_code(&content, Some(&file), &module)));
                entry.insert("providers".into(), Value::Object(c.collect_from_entity_providers(&file, Some(&module))));
            } else {
                entry.insert("template".into(), Value::Object(c.collect_from_template(&content, Some(&file), &module)));
            }
            files.insert(rel, Value::Object(entry));
        }
    }
    let by_module = c.get_entities_by_module();
    let resolved = c.resolve_duplicate_conflicts(by_module.clone());
    let out = json!({"modules": modules, "files": files, "byModule": by_module, "resolved": resolved});
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
