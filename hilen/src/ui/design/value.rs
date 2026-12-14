use std::{any::type_name, collections::HashMap, ops::Range, sync::Arc};

use parking_lot::Mutex;

use crate::{
    deps::refs::{Own, Weak},
    gm::{
        LossyConvert,
        flat::{FillRule, Point, Size},
    },
    ui::{
        Anchor, CheckBoxMark, ChipPick, Color, DynamicColor, ImageMode, TextAlignment, ThemeMode, UIColor,
        VerticalAlignment, View, WeakView,
        design::{run::call_closure, source::Stmt},
    },
};

/// A value of a design while it runs: a literal, a color, a view, a
/// closure or the name of an enum value like `TextAlignment::Center`.
#[derive(Clone)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Color(UIColor),
    List(Vec<Value>),
    /// Whole numbers from the first up to the second, which is left out.
    Range(i64, i64),
    Path(Vec<String>),
    View(WeakView),
    /// A view made by `Label::new()` that no superview owns yet.
    Fresh(Fresh),
    /// What `view.place()` gives, the layout rules of that view.
    Placer(WeakView),
    /// A public `Event` field of a view, like `slider.on_change`.
    Event(WeakView, String),
    Closure(DesignClosure),
}

#[derive(Clone)]
pub struct Fresh {
    pub(crate) view: WeakView,
    pub(crate) own:  Arc<Mutex<Option<Own<dyn View>>>>,
}

pub(crate) type Scope = HashMap<String, Value>;

/// A closure of a design, run by the event it was given to.
#[derive(Clone)]
pub struct DesignClosure {
    pub(crate) params: Arc<Vec<String>>,
    pub(crate) body:   Arc<Vec<Stmt>>,
    pub(crate) scope:  Scope,
}

impl DesignClosure {
    pub fn call(&self, args: Vec<Value>) {
        call_closure(self, args);
    }
}

impl Value {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Unit => "nothing",
            Self::Bool(_) => "a bool",
            Self::Int(_) | Self::Float(_) => "a number",
            Self::Str(_) => "a text",
            Self::Color(_) => "a color",
            Self::List(_) => "a list",
            Self::Range(..) => "a range",
            Self::Path(_) => "a name",
            Self::View(_) | Self::Fresh(_) => "a view",
            Self::Placer(_) => "the place rules of a view",
            Self::Event(..) => "an event",
            Self::Closure(_) => "a closure",
        }
    }

    pub(crate) fn view(&self) -> Option<WeakView> {
        match self {
            Self::View(view) => Some(*view),
            Self::Fresh(fresh) => Some(fresh.view),
            _ => None,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Self::Int(int) => Some(int.lossy_convert()),
            Self::Float(float) => Some(*float),
            _ => None,
        }
    }
}

fn expected(what: &str, value: &Value) -> String {
    format!("this takes {what}, not {}", value.kind())
}

pub(crate) fn short_name<T: ?Sized>() -> &'static str {
    let full = type_name::<T>();
    let base = full.split('<').next().unwrap_or(full);
    base.rsplit("::").next().unwrap_or(base)
}

pub fn closure_of(value: &Value) -> Result<DesignClosure, String> {
    match value {
        Value::Closure(closure) => Ok(closure.clone()),
        other => Err(expected("a closure", other)),
    }
}

/// Makes the argument of a setter out of a value of a design. A type it
/// cannot make answers with an error when a design passes it, so a setter
/// with such an argument still builds.
pub trait FromValue: Sized {
    fn from_value(value: &Value) -> Result<Self, String>;
}

impl<T> FromValue for T {
    default fn from_value(_: &Value) -> Result<Self, String> {
        Err(format!("a design cannot pass a `{}` yet", short_name::<T>()))
    }
}

impl FromValue for bool {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Bool(value) => Ok(*value),
            other => Err(expected("true or false", other)),
        }
    }
}

impl FromValue for f64 {
    fn from_value(value: &Value) -> Result<Self, String> {
        value.number().ok_or_else(|| expected("a number", value))
    }
}

impl FromValue for f32 {
    fn from_value(value: &Value) -> Result<Self, String> {
        f64::from_value(value).map(LossyConvert::lossy_convert)
    }
}

macro_rules! from_int {
    ($($int:ty),*) => {$(
        impl FromValue for $int {
            fn from_value(value: &Value) -> Result<Self, String> {
                match value {
                    Value::Int(int) => <$int>::try_from(*int).map_err(|_| format!("{int} does not fit here")),
                    other => Err(expected("a whole number", other)),
                }
            }
        }
    )*};
}

from_int!(usize, u8, u16, u32, u64, i32, i64);

impl FromValue for Range<usize> {
    fn from_value(value: &Value) -> Result<Self, String> {
        let Value::Range(start, end) = value else {
            return Err(expected("a range like `0..4`", value));
        };
        let whole = |int: i64| usize::try_from(int).map_err(|_| format!("{int} does not fit a range here"));
        Ok(whole(*start)?..whole(*end)?)
    }
}

impl FromValue for String {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Str(text) => Ok(text.clone()),
            other => Err(expected("a text", other)),
        }
    }
}

impl FromValue for UIColor {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Color(color) => Ok(*color),
            other => Err(expected("a color", other)),
        }
    }
}

impl FromValue for Color {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Color(UIColor::Plain(color)) => Ok(*color),
            Value::Color(UIColor::Dynamic(_)) => {
                Err("this takes a plain `Color`, not a `DynamicColor`".to_string())
            }
            other => Err(expected("a color", other)),
        }
    }
}

impl FromValue for DynamicColor {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Color(UIColor::Dynamic(color)) => Ok(*color),
            other => Err(expected("a `DynamicColor`", other)),
        }
    }
}

impl FromValue for Point {
    fn from_value(value: &Value) -> Result<Self, String> {
        let (x, y) = <(f32, f32)>::from_value(value)?;
        Ok(Point::new(x, y))
    }
}

impl FromValue for Size {
    fn from_value(value: &Value) -> Result<Self, String> {
        let (width, height) = <(f32, f32)>::from_value(value)?;
        Ok(Size::new(width, height))
    }
}

impl FromValue for WeakView {
    fn from_value(value: &Value) -> Result<Self, String> {
        value.view().ok_or_else(|| expected("a view", value))
    }
}

impl FromValue for Own<dyn View> {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Fresh(fresh) => fresh
                .own
                .lock()
                .take()
                .ok_or_else(|| "this view has a superview already, a view goes in 1 place".to_string()),
            Value::View(_) => {
                Err("this view has a superview already, pass a view made with `new()`".to_string())
            }
            other => Err(expected("a view made with `new()`", other)),
        }
    }
}

impl FromValue for DesignClosure {
    fn from_value(value: &Value) -> Result<Self, String> {
        closure_of(value)
    }
}

impl<T> FromValue for Option<T> {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Unit => Ok(None),
            other => T::from_value(other).map(Some),
        }
    }
}

impl<T> FromValue for Vec<T> {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::List(items) => items.iter().map(T::from_value).collect(),
            other => Err(expected("a list like `[a, b]`", other)),
        }
    }
}

impl<A, B> FromValue for (A, B) {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::List(items) if items.len() == 2 => {
                Ok((A::from_value(&items[0])?, B::from_value(&items[1])?))
            }
            other => Err(expected("a pair like `(a, b)`", other)),
        }
    }
}

impl<A, B, C> FromValue for (A, B, C) {
    fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::List(items) if items.len() == 3 => Ok((
                A::from_value(&items[0])?,
                B::from_value(&items[1])?,
                C::from_value(&items[2])?,
            )),
            other => Err(expected("3 values like `(a, b, c)`", other)),
        }
    }
}

/// An enum a design names by its variant, `ChipPick::One` or a bare `One`.
macro_rules! from_variant {
    ($($enum:ident { $($variant:ident),* $(,)? })*) => {$(
        impl FromValue for $enum {
            fn from_value(value: &Value) -> Result<Self, String> {
                let Value::Path(path) = value else {
                    return Err(expected(concat!("a `", stringify!($enum), "`"), value));
                };
                if path.len() > 1 && path[path.len() - 2] != stringify!($enum) {
                    return Err(format!("this takes a `{}`, not `{}`", stringify!($enum), path.join("::")));
                }
                match path.last().map(String::as_str) {
                    $(Some(stringify!($variant)) => Ok($enum::$variant),)*
                    _ => Err(format!(
                        "`{}` is no `{}`, it has {}",
                        path.join("::"),
                        stringify!($enum),
                        [$(stringify!($variant)),*].join(", "),
                    )),
                }
            }
        }
    )*};
}

from_variant! {
    TextAlignment { Left, Center, Right }
    VerticalAlignment { Top, Center }
    ImageMode { Fill, AspectFit, AspectFill }
    ChipPick { One, Many }
    CheckBoxMark { Dot, Check }
    FillRule { NonZero, EvenOdd }
    ThemeMode { System, Light, Dark }
    Anchor {
        Top, Bot, Left, Right, Width, Height, MaxWidth, MaxHeight, MinWidth, MinHeight, CenterX, CenterY,
        Center, X, Y,
    }
}

/// Makes a value of a design out of what a call answered or an event
/// passed. Anything it does not know is `Unit`.
pub trait IntoValue {
    fn into_value(self) -> Value;
}

impl<T> IntoValue for T {
    default fn into_value(self) -> Value {
        Value::Unit
    }
}

impl IntoValue for bool {
    fn into_value(self) -> Value {
        Value::Bool(self)
    }
}

impl IntoValue for f32 {
    fn into_value(self) -> Value {
        Value::Float(self.into())
    }
}

impl IntoValue for f64 {
    fn into_value(self) -> Value {
        Value::Float(self)
    }
}

macro_rules! into_int {
    ($($int:ty),*) => {$(
        impl IntoValue for $int {
            fn into_value(self) -> Value {
                i64::try_from(self).map_or(Value::Unit, Value::Int)
            }
        }
    )*};
}

into_int!(usize, u8, u16, u32, u64, i32, i64);

impl IntoValue for String {
    fn into_value(self) -> Value {
        Value::Str(self)
    }
}

impl IntoValue for &str {
    fn into_value(self) -> Value {
        Value::Str(self.to_string())
    }
}

impl<T> IntoValue for Vec<T> {
    fn into_value(self) -> Value {
        Value::List(self.into_iter().map(IntoValue::into_value).collect())
    }
}

impl<T: View + 'static> IntoValue for Weak<T> {
    fn into_value(self) -> Value {
        let view: WeakView = self;
        Value::View(view)
    }
}

impl IntoValue for WeakView {
    fn into_value(self) -> Value {
        Value::View(self)
    }
}

impl<T: View + 'static> IntoValue for Own<T> {
    fn into_value(self) -> Value {
        fresh(self)
    }
}

impl IntoValue for Own<dyn View> {
    fn into_value(self) -> Value {
        fresh(self)
    }
}

pub(crate) fn fresh(own: Own<dyn View>) -> Value {
    Value::Fresh(Fresh {
        view: own.weak_view(),
        own:  Arc::new(Mutex::new(Some(own))),
    })
}
