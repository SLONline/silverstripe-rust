//! `SilverStripe\Dev\TestKernel` – the kernel of the tests: the `dev` environment, tests included,
//! the UTC timezone (the Rust code computes dates in UTC anyway), errors left to the test runner

use crate::core::core_kernel::CoreKernel;
use crate::core::kernel::{Kernel, DEV};

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\TestKernel";

/// `TestKernel`: a CoreKernel set up for the tests
pub struct TestKernel {
    /// the CoreKernel (the PHP parent class)
    pub core: CoreKernel,
}

impl TestKernel {
    /// __construct($basePath)
    pub fn new(base_path: &str) -> TestKernel {
        let mut core = CoreKernel::new(base_path);
        let _ = core.set_environment(DEV);
        core.base.include_tests = true;
        TestKernel { core }
    }

    /// reset(): `dev` again (the kernel's environment is SS_ENVIRONMENT_TYPE, which
    /// Director::get_environment_type() reads) and bootPHP() (date_default_timezone_set('UTC'))
    pub fn reset() {
        crate::core::environment::Environment::set_env("SS_ENVIRONMENT_TYPE", crate::php_serialize::PhpValue::str(DEV));
    }

    /// getIncludeTests()
    pub fn get_include_tests(&self) -> bool {
        true
    }
}

impl Kernel for TestKernel {
    fn boot(&mut self, flush: bool) -> Result<(), String> {
        self.core.boot(flush)
    }

    fn is_flushed(&self) -> Option<bool> {
        self.core.is_flushed()
    }

    fn get_environment(&self) -> String {
        self.core.get_environment()
    }

    fn set_environment(&mut self, environment: &str) -> Result<(), String> {
        self.core.set_environment(environment)
    }
}
