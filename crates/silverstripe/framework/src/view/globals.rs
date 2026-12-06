//! Template global providers (Director, Permission, Security, i18n, ModuleResourceLoader, …)

use std::rc::Rc;

use crate::security::Member;
use crate::view::render::{Globals, Renderer};
use crate::view::value::Value;

fn arg_str(args: &[Value], i: usize, r: &Renderer) -> Option<String> {
    args.get(i).map(|a| a.raw(r))
}

/// The site-wide template globals (`$BaseHref`, `$IsDev`, `$HasPerm`, `$CurrentPage`, …) of one request.
pub struct SiteGlobals {
    /// the current controller (`$CurrentPage`)
    pub controller: Value,
    /// the logged-in member, for permission checks
    pub viewer: Option<Rc<Member>>,
    /// the environment type (`dev`, `test` or `live`)
    pub env_type: String,
}

impl Globals for SiteGlobals {
    fn global(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "absolutebaseurl" | "basehref" => Value::text(r.req.absolute_base_url()),
            "baseurl" => Value::text(r.req.base_url()),
            "isdev" => Value::Bool(self.env_type == "dev"),
            "istest" => Value::Bool(self.env_type == "test"),
            "islive" => Value::Bool(self.env_type == "live"),
            "is_ajax" | "isajax" => Value::Bool(false),
            "now" => Value::Datetime(crate::view::dbfield::now()),
            "themedresourceurl" => match r.engine.themed_resource_url(&arg_str(args, 0, r).unwrap_or_default()) {
                Some(u) => Value::text(u),
                None => Value::Null,
            },
            "resourceurl" => Value::text(r.engine.module_resource_url(&arg_str(args, 0, r).unwrap_or_default())),
            "resourcepath" => Value::text(
                crate::manifest::module_resource_loader::ModuleResourceLoader::resource_path(&arg_str(args, 0, r).unwrap_or_default())
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            ),
            // GenericTemplateGlobalProvider::ModulePath()
            "modulepath" => match r.engine.module_path(&arg_str(args, 0, r).unwrap_or_default()) {
                Some(p) => Value::text(p),
                None => Value::Null,
            },
            "i18nlocale" | "get_locale" => Value::text("en_US"),
            "i18nscriptdirection" => Value::text("ltr"),
            "hasperm" => {
                let code = arg_str(args, 0, r).unwrap_or_default();
                Value::Bool(self.viewer.as_ref().is_some_and(|m| m.check(&[code.as_str()])))
            }
            "currentmember" | "currentuser" => Value::Null,
            "currentpage" => self.controller.clone(),
            "currentreadingmode" => Value::text("Stage.Live"),
            "loginurl" => Value::text("Security/login"),
            "logouturl" => Value::text("Security/logout"),
            "lostpasswordurl" => Value::text("Security/lostpassword"),
            _ => return None,
        })
    }
}
