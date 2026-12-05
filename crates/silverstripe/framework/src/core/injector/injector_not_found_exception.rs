//! `SilverStripe\Core\Injector\InjectorNotFoundException`

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InjectorNotFoundException(pub String);

impl std::fmt::Display for InjectorNotFoundException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InjectorNotFoundException {}
