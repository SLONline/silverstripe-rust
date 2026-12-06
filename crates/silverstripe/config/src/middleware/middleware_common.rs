//! `SilverStripe\Config\Middleware\MiddlewareCommon` – the disable flag of a middleware

use crate::collections::config_collection_interface::Exclude;

/// `MiddlewareCommon`: the disable flag shared by the middlewares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MiddlewareCommon {
    disable_flag: i64,
}

impl MiddlewareCommon {
    /// `__construct($disableFlag)`: the middleware is skipped when `$excludeMiddleware` has all of `disable_flag` set.
    pub fn new(disable_flag: i64) -> MiddlewareCommon {
        MiddlewareCommon { disable_flag }
    }

    /// setDisableFlag()
    pub fn set_disable_flag(&mut self, disable_flag: i64) -> &mut Self {
        self.disable_flag = disable_flag;
        self
    }

    /// getDisableFlag()
    pub fn get_disable_flag(&self) -> i64 {
        self.disable_flag
    }

    /// enabled($excludeMiddleware)
    pub fn enabled(&self, exclude: Exclude) -> bool {
        match exclude {
            Exclude::All => false,
            Exclude::Flags(_) if self.disable_flag == 0 => true,
            Exclude::Flags(f) => (f & self.disable_flag) != self.disable_flag,
        }
    }
}
