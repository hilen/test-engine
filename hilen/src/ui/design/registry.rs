use std::{any::TypeId, collections::HashMap, sync::LazyLock};

use parking_lot::Mutex;

use crate::{
    deps::refs::{Own, Weak},
    ui::{
        Placer, Setup, View, ViewData, WeakView,
        design::value::{DesignClosure, Value, short_name},
    },
};

pub type CallFn = fn(&Value, &[Value]) -> Result<Value, String>;
pub type StaticFn = fn(&[Value]) -> Result<Value, String>;
pub type EventFn = fn(&Value, DesignClosure) -> Result<(), String>;
type MakeFn = fn() -> Own<dyn View>;

#[derive(Default)]
struct Registry {
    views:   HashMap<&'static str, MakeFn>,
    names:   HashMap<TypeId, &'static str>,
    calls:   HashMap<(&'static str, &'static str), CallFn>,
    statics: HashMap<(&'static str, &'static str), StaticFn>,
    events:  HashMap<(&'static str, &'static str), EventFn>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

pub fn register_view<V: View + Default + 'static>(name: &'static str) {
    let mut registry = REGISTRY.lock();
    registry.views.insert(name, || -> Own<dyn View> { V::new() });
    registry.names.insert(TypeId::of::<V>(), name);
}

/// `owner` is the name of a type, or `*` for a call every view has.
pub fn register_call(owner: &'static str, name: &'static str, call: CallFn) {
    REGISTRY.lock().calls.insert((owner, name), call);
}

pub fn register_static(owner: &'static str, name: &'static str, call: StaticFn) {
    REGISTRY.lock().statics.insert((owner, name), call);
}

pub fn register_event(owner: &'static str, name: &'static str, event: EventFn) {
    REGISTRY.lock().events.insert((owner, name), event);
}

pub fn arity(args: &[Value], count: usize) -> Result<(), String> {
    if args.len() == count {
        Ok(())
    } else {
        Err(format!(
            "this call takes {count} arguments, the design passes {}",
            args.len()
        ))
    }
}

pub(crate) fn make_view(name: &str) -> Option<Own<dyn View>> {
    let make = REGISTRY.lock().views.get(name).copied()?;
    Some(make())
}

pub(crate) fn type_name(view: WeakView) -> Option<&'static str> {
    REGISTRY.lock().names.get(&view.as_any().type_id()).copied()
}

pub(crate) fn call(owner: &str, name: &str) -> Option<CallFn> {
    REGISTRY.lock().calls.get(&(owner, name)).copied()
}

pub(crate) fn static_call(owner: &str, name: &str) -> Option<StaticFn> {
    REGISTRY.lock().statics.get(&(owner, name)).copied()
}

pub(crate) fn event(owner: &str, name: &str) -> Option<EventFn> {
    REGISTRY.lock().events.get(&(owner, name)).copied()
}

fn live(target: &Value) -> Result<WeakView, String> {
    let view = target.view().ok_or_else(|| format!("{} has no such call", target.kind()))?;
    if view.is_null() {
        return Err("this view is gone".to_string());
    }
    Ok(view)
}

/// How a generated call reaches the value it is made on: a view of 1
/// type, any view, or the place rules of a view.
pub trait DesignTarget {
    fn with_ref<R>(target: &Value, action: impl FnOnce(&Self) -> R) -> Result<R, String>;
    fn with_weak<R>(target: &Value, action: impl FnOnce(Weak<Self>) -> R) -> Result<R, String>;
}

impl<V: View + 'static> DesignTarget for V {
    fn with_ref<R>(target: &Value, action: impl FnOnce(&Self) -> R) -> Result<R, String> {
        Self::with_weak(target, |view| action(&*view))
    }

    fn with_weak<R>(target: &Value, action: impl FnOnce(Weak<Self>) -> R) -> Result<R, String> {
        let view = live(target)?;
        let typed = view
            .downcast::<V>()
            .ok_or_else(|| format!("this call is for a `{}`", short_name::<V>()))?;
        Ok(action(typed))
    }
}

impl DesignTarget for dyn View {
    fn with_ref<R>(target: &Value, action: impl FnOnce(&Self) -> R) -> Result<R, String> {
        Self::with_weak(target, |view| action(&*view))
    }

    fn with_weak<R>(target: &Value, action: impl FnOnce(Weak<Self>) -> R) -> Result<R, String> {
        Ok(action(live(target)?))
    }
}

impl DesignTarget for Placer {
    fn with_ref<R>(target: &Value, action: impl FnOnce(&Self) -> R) -> Result<R, String> {
        let Value::Placer(view) = target else {
            return Err(format!("{} has no place rules", target.kind()));
        };
        Ok(action(view.place()))
    }

    fn with_weak<R>(_: &Value, _: impl FnOnce(Weak<Self>) -> R) -> Result<R, String> {
        Err("the place rules have no call on a weak handle".to_string())
    }
}
