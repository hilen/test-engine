use crate::ui::View;

/// The address a view stands for, like a link on a web page. A middle click
/// on the view, or a click with Cmd or Ctrl held, opens it apart from the
/// app, see `LinkClick`. A plain tap stays the view's own.
#[ui_proc::design_calls]
pub trait ViewLink {
    /// An absolute `http`, `https`, `mailto` or `tel` address, or a path of
    /// the page in the form `Router::push` takes, like `forum/12`. An empty
    /// text takes the link away.
    fn set_link(&self, address: impl ToString) -> &Self;

    fn link(&self) -> Option<&str>;
}

impl<T: ?Sized + View> ViewLink for T {
    fn set_link(&self, address: impl ToString) -> &Self {
        let address = address.to_string();
        self.__base_view().link = (!address.is_empty()).then_some(address);
        self
    }

    fn link(&self) -> Option<&str> {
        self.__base_view().link.as_deref()
    }
}
