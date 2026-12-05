//! `ss-rust relation-validation` – RelationValidationService::validateRelations() and inspectClasses() of
//! every DataObject class, for tools/relation-validation-compare.sh.

use framework::core::class_info::ClassInfo;
use framework::dev::validation::relation_validation_service::RelationValidationService;

pub fn run() -> String {
    let mut out = String::from("== validateRelations\n");
    RelationValidationService::with_singleton(|s| {
        for m in s.validate_relations() {
            out.push_str(&format!("{m}\n"));
        }
        out.push_str("== inspectClasses\n");
        for m in s.inspect_classes(&ClassInfo::subclasses_for("SilverStripe\\ORM\\DataObject", true)) {
            out.push_str(&format!("{m}\n"));
        }
        out.push_str("== inspectClasses non-DataObject\n");
        for m in s.inspect_classes(&["SilverStripe\\Control\\Controller".to_string()]) {
            out.push_str(&format!("{m}\n"));
        }
    });
    out
}
