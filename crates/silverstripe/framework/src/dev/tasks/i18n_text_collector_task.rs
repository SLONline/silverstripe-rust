//! SilverStripe\Dev\Tasks\i18nTextCollectorTask – runs i18nTextCollector over all modules and
//! writes their `lang/{locale}.yml` master tables. `SS_RUST_I18N_SAVE_PATH` redirects the files
//! written (baseSavePath) so a test never overwrites the modules' own language files.

use crate::cli::console::{Input, InputOption, OptionMode};
use crate::dev::build_task::BuildTask;
use crate::dev::command::dev_command::SUCCESS;
use crate::i18n::text_collection::i18n_text_collector::I18nTextCollector;
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

#[allow(non_camel_case_types)]
/// `i18nTextCollectorTask`: the build task that collects the translatable strings
pub struct i18nTextCollectorTask;

impl i18nTextCollectorTask {
    /// getIsMerge(): `--merge` is on unless `--no-merge` is given
    fn get_is_merge(input: &Input) -> bool {
        let mut merge = true;
        for (k, v) in &input.options {
            if k == "merge" {
                merge = v.as_deref().map(|v| !v.is_empty() && v != "0").unwrap_or(true);
            } else if k == "no-merge" {
                merge = false;
            }
        }
        merge
    }
}

impl PolyCommand for i18nTextCollectorTask {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "BUILDTASK_CAN_RUN"]
    }

    fn get_name(&self) -> String {
        crate::dev::build_task::task_name(self)
    }

    fn get_description(&self) -> String {
        "Traverses through files in order to collect the \"entity master tables\" stored in each module.".into()
    }

    fn get_title(&self) -> String {
        self.title().into()
    }

    fn get_options(&self) -> Vec<InputOption> {
        vec![
            InputOption::new("locale", None, OptionMode::Required, "Sets default locale"),
            InputOption::new(
                "writer",
                None,
                OptionMode::Required,
                "Custom writer class (must implement the <info>SilverStripe\\i18n\\Messages\\Writer</> interface)",
            ),
            InputOption::new("module", None, OptionMode::Required, "One or more modules to limit collection (comma-separated)"),
            InputOption::new(
                "merge",
                None,
                OptionMode::Negatable,
                "Merge new strings with existing ones already defined in language files <comment>[default: true]</comment>",
            )
            .with_default("1"),
        ]
    }

    fn can_run_in_browser(&self) -> bool {
        true
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.build_task_run(ds, input, output)
    }
}

impl BuildTask for i18nTextCollectorTask {
    fn class_name(&self) -> &'static str {
        "SilverStripe\\Dev\\Tasks\\i18nTextCollectorTask"
    }

    fn command_name(&self) -> &'static str {
        "i18nTextCollectorTask"
    }

    fn title(&self) -> &'static str {
        "i18n Textcollector Task"
    }

    fn execute(&self, _ds: &DataStore, input: &Input, _output: &mut PolyOutput) -> i32 {
        let locale = input.get_option_value("locale");
        let mut collector = I18nTextCollector::new(locale.as_deref());
        if let Ok(p) = std::env::var("SS_RUST_I18N_SAVE_PATH") {
            if !p.is_empty() {
                collector.base_save_path = p.into();
            }
        }
        let merge = Self::get_is_merge(input);
        // only the YamlWriter exists here: a custom `--writer` must name a Writer implementation
        if let Some(writer) = input.get_option_value("writer").filter(|w| !w.is_empty()) {
            if !writer.trim_start_matches('\\').eq_ignore_ascii_case("SilverStripe\\i18n\\Messages\\YamlWriter") {
                panic!("The writer option must be the name of a class that implements SilverStripe\\i18n\\Messages\\Writer");
            }
        }
        let modules: Vec<String> = input.get_option_value("module").filter(|m| !m.is_empty()).map(|m| m.split(',').map(|s| s.to_string()).collect()).unwrap_or_default();
        collector.run(&modules, merge);
        SUCCESS
    }
}
