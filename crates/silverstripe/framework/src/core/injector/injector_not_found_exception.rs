//! `SilverStripe\Core\Injector\InjectorNotFoundException`

/// `InjectorNotFoundException`: a service or class the injector cannot create; holds the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InjectorNotFoundException(pub String);

impl std::fmt::Display for InjectorNotFoundException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InjectorNotFoundException {}
