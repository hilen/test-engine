//! `load-ui` of `hilen-inspect`: the views of a design over the whole
//! window, built with no build of the app, see docs/design.md.

use parking_lot::Mutex;

use crate::{
    inspect::{
        InspectService,
        protocol::{AppCommand, DesignFile},
        window::from_main,
    },
    ui::WeakView,
};

static LAYER: Mutex<Option<WeakView>> = Mutex::new(None);

/// Builds the design on the main thread and answers with the fresh tree, or
/// with the line that did not build.
pub(super) fn answer_load(source: String, files: Vec<DesignFile>) -> AppCommand {
    match from_main(move || load(source, files)) {
        Ok(()) => InspectService::send_ui(),
        Err(error) => AppCommand::Error(error),
    }
}

pub(super) fn answer_close() -> AppCommand {
    from_main(close);
    InspectService::send_ui()
}

#[cfg(feature = "design")]
fn load(source: String, files: Vec<DesignFile>) -> Result<(), String> {
    use base64::{Engine, engine::general_purpose::STANDARD};

    use crate::ui::{Container, Setup, UIManager, ViewData, add_design_file, build_design};

    for file in files {
        let bytes = STANDARD
            .decode(&file.data)
            .map_err(|error| format!("{} came broken: {error}", file.name))?;
        add_design_file(&file.name, &bytes)?;
    }
    close();
    let layer = UIManager::root_view().add_subview_to_root(Container::new());
    layer.place().back();
    let root: WeakView = layer;
    *LAYER.lock() = Some(root);
    build_design(root, &source).map_err(|error| {
        close();
        error.to_string()
    })
}

#[cfg(not(feature = "design"))]
fn load(_: String, _: Vec<DesignFile>) -> Result<(), String> {
    Err("this app is built without the `design` feature of hilen".to_string())
}

fn close() {
    use crate::ui::ViewSubviews;

    if let Some(mut layer) = LAYER.lock().take()
        && layer.is_ok()
    {
        layer.remove_from_superview();
    }
}
