//! `SilverStripe\Control\NestedController` – a controller that delegates to another one
//! (ModelAsController to the page's controller).

/// `SilverStripe\Control\NestedController`: a controller that delegates to another one.
pub trait NestedController {
    /// The nested controller type.
    type Controller;

    /// getNestedController()
    fn get_nested_controller(&mut self) -> Option<Self::Controller>;
}
