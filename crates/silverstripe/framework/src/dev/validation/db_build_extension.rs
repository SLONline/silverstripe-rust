//! `SilverStripe\Dev\Validation\DbBuildExtension` – runs the RelationValidationService after dev/build
//! when its `output_enabled` is set.

use crate::core::config::config::Config;
use crate::dev::validation::relation_validation_service::{RelationValidationService, RELATION_VALIDATION_SERVICE};

/// `DbBuildExtension`: the DbBuild extension
pub struct DbBuildExtension;

impl DbBuildExtension {
    /// onAfterBuild()
    pub fn on_after_build() {
        if !Config::for_class(RELATION_VALIDATION_SERVICE).get_bool("output_enabled") {
            return;
        }
        RelationValidationService::with_singleton(|s| s.execute_validation());
    }
}
