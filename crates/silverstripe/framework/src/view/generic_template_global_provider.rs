//! `SilverStripe\View\GenericTemplateGlobalProvider` – the `$ModulePath(name)` and `$List(class)`
//! template globals

use super::template_global_provider::TemplateGlobalProvider;
use crate::manifest::module_loader::ModuleLoader;

/// `GenericTemplateGlobalProvider`: provides the `$ModulePath` and `$List` template globals.
pub struct GenericTemplateGlobalProvider;

impl TemplateGlobalProvider for GenericTemplateGlobalProvider {
    fn get_template_global_variables() -> Vec<(&'static str, &'static str)> {
        vec![("ModulePath", "ModulePath"), ("List", "getDataList")]
    }
}

impl GenericTemplateGlobalProvider {
    /// ModulePath($name): the path of a module relative to the base path (`framework` and
    /// `frameworkadmin` are the legacy names of silverstripe/framework and silverstripe/admin)
    pub fn module_path(name: &str) -> Result<String, String> {
        let name = match name {
            "framework" => "silverstripe/framework",
            "frameworkadmin" => "silverstripe/admin",
            n => n,
        };
        // the server has no booted kernel: the manifest of the base path (CoreKernel::__construct())
        if !ModuleLoader::inst().has_manifest() {
            ModuleLoader::inst().push_manifest(crate::manifest::module_manifest::ModuleManifest::new(&crate::default_base_path().to_string_lossy()));
        }
        // a missing module is `null->getRelativePath()` in PHP
        ModuleLoader::get_module(name).map(|m| m.get_relative_path()).ok_or_else(|| "Call to a member function getRelativePath() on null".to_string())
    }

    /// getDataList($className): `DataList::create($className)` (`$List(Class)` in templates)
    pub fn get_data_list(class_name: &str) -> crate::orm::data_list::DataList {
        crate::orm::data_list::DataList::create(class_name)
    }

    /// the globals of this provider every template sees (after the renderer's own globals)
    pub fn global(name: &str, args: &[crate::view::value::Value], r: &crate::view::render::Renderer) -> Option<crate::view::value::Value> {
        match name {
            "list" => {
                let class = args.first().map(|a| a.raw(r)).unwrap_or_default();
                Some(crate::orm::data_object_view::DataListView::value(Self::get_data_list(&class)))
            }
            _ => None,
        }
    }
}
