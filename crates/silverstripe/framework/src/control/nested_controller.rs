//! `SilverStripe\Control\NestedController` – a controller that delegates to another one
//! (ModelAsController to the page's controller).

pub trait NestedController {
    type Controller;

    /// getNestedController()
    fn get_nested_controller(&mut self) -> Option<Self::Controller>;
}
