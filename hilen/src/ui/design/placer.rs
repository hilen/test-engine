use crate::ui::{
    Anchor, ViewData, WeakView,
    design::{
        registry::arity,
        value::{FromValue, Value},
    },
};

const NAMES: &[&str] = &[
    "anchor",
    "relative",
    "above",
    "below",
    "at_right",
    "same",
    "same_size",
    "same_x",
    "same_y",
    "same_width",
    "same_height",
    "relative_width",
    "relative_height",
    "relative_size",
    "between",
    "between_super",
    "wrap_around",
];

/// The place rules that name another view. Their engine methods are
/// generic over the type of that view, so a macro cannot call them, and
/// they are called here with the view as it is.
pub(crate) fn call(view: WeakView, name: &str, args: &[Value]) -> Option<Result<(), String>> {
    NAMES.contains(&name).then(|| place(view, name, args))
}

fn place(view: WeakView, name: &str, args: &[Value]) -> Result<(), String> {
    let place = view.place();
    let other = |index: usize| WeakView::from_value(&args[index]);
    let number = |index: usize| f32::from_value(&args[index]);
    let anchor = |index: usize| Anchor::from_value(&args[index]);
    match name {
        "anchor" | "relative" => {
            arity(args, 3)?;
            if name == "anchor" {
                place.anchor(anchor(0)?, other(1)?, number(2)?);
            } else {
                place.relative(anchor(0)?, other(1)?, number(2)?);
            }
        }
        "above" | "below" | "at_right" => {
            arity(args, 2)?;
            let (other, offset) = (other(0)?, number(1)?);
            match name {
                "above" => place.above(other, offset),
                "below" => place.below(other, offset),
                _ => place.at_right(other, offset),
            };
        }
        "same" => {
            arity(args, 2)?;
            let other = other(1)?;
            for side in Vec::<Anchor>::from_value(&args[0])? {
                place.same([side], other);
            }
        }
        "relative_width" | "relative_height" | "relative_size" => {
            arity(args, 2)?;
            let (other, ratio) = (other(0)?, number(1)?);
            match name {
                "relative_width" => place.relative_width(other, ratio),
                "relative_height" => place.relative_height(other, ratio),
                _ => place.relative_size(other, ratio),
            };
        }
        "between" => {
            arity(args, 2)?;
            place.between(other(0)?, other(1)?);
        }
        "between_super" => {
            arity(args, 2)?;
            place.between_super(other(0)?, anchor(1)?);
        }
        _ => {
            arity(args, 1)?;
            let other = other(0)?;
            match name {
                "same_size" => place.same_size(other),
                "same_x" => place.same_x(other),
                "same_y" => place.same_y(other),
                "same_width" => place.same_width(other),
                "same_height" => place.same_height(other),
                _ => place.wrap_around(other),
            };
        }
    }
    Ok(())
}
