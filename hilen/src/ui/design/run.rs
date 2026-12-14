use std::sync::Arc;

use log::warn;

use crate::{
    deps::refs::Own,
    ui::{
        Color, DynamicColor, UIColor, View, ViewSubviews, WeakView,
        design::{
            placer,
            registry::{self, arity},
            source::{DesignError, Expr, ExprKind, Stmt, StmtKind, parse},
            value::{DesignClosure, FromValue, Scope, Value, closure_of, fresh},
        },
    },
};

/// Builds the views of `source` into `root`, which the lines call `self`.
/// An error names the line, and the views made before it stay.
pub fn build_design(root: WeakView, source: &str) -> Result<(), DesignError> {
    let stmts = parse(source)?;
    let mut scope = Scope::new();
    scope.insert("self".to_string(), Value::View(root));
    run(&mut scope, &stmts)
}

pub(crate) fn call_closure(closure: &DesignClosure, args: Vec<Value>) {
    let mut scope = closure.scope.clone();
    for (param, value) in closure.params.iter().zip(args) {
        if param != "_" {
            scope.insert(param.clone(), value);
        }
    }
    if let Err(error) = run(&mut scope, &closure.body) {
        warn!("A closure of a design failed: {error}");
    }
}

fn run(scope: &mut Scope, stmts: &[Stmt]) -> Result<(), DesignError> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Let(name, expr) => {
                let value = eval(scope, expr)?;
                scope.insert(name.clone(), value);
            }
            StmtKind::Expr(expr) => {
                eval(scope, expr)?;
            }
        }
    }
    Ok(())
}

fn eval(scope: &Scope, expr: &Expr) -> Result<Value, DesignError> {
    let at = |message: String| DesignError::line(expr.line, message);
    match &expr.kind {
        ExprKind::Str(text) => Ok(Value::Str(text.clone())),
        ExprKind::Int(int) => Ok(Value::Int(*int)),
        ExprKind::Float(float) => Ok(Value::Float(*float)),
        ExprKind::Bool(value) => Ok(Value::Bool(*value)),
        ExprKind::Neg(inner) => match eval(scope, inner)? {
            Value::Int(int) => Ok(Value::Int(-int)),
            Value::Float(float) => Ok(Value::Float(-float)),
            other => Err(at(format!("a minus goes before a number, not {}", other.kind()))),
        },
        ExprKind::Path(path) => path_value(scope, path).map_err(at),
        ExprKind::List(items) => Ok(Value::List(
            items.iter().map(|item| eval(scope, item)).collect::<Result<_, _>>()?,
        )),
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            let whole = |part: &Expr| match eval(scope, part)? {
                Value::Int(int) => Ok(int),
                other => Err(at(format!("a range is of whole numbers, not {}", other.kind()))),
            };
            let (start, end) = (whole(start)?, whole(end)?);
            Ok(Value::Range(
                start,
                if *inclusive { end.saturating_add(1) } else { end },
            ))
        }
        ExprKind::Closure { params, body } => Ok(Value::Closure(DesignClosure {
            params: Arc::new(params.clone()),
            body:   Arc::new(body.clone()),
            scope:  scope.clone(),
        })),
        ExprKind::Field { base, name } => {
            let base = eval(scope, base)?;
            let view = base
                .view()
                .ok_or_else(|| at(format!("{} has no field `{name}`", base.kind())))?;
            Ok(Value::Event(view, name.clone()))
        }
        ExprKind::Call { path, args } => {
            let args = args.iter().map(|arg| eval(scope, arg)).collect::<Result<Vec<_>, _>>()?;
            static_call(path, &args).map_err(at)
        }
        ExprKind::Method {
            receiver,
            name,
            generic,
            args,
        } => {
            let receiver = eval(scope, receiver)?;
            let args = args.iter().map(|arg| eval(scope, arg)).collect::<Result<Vec<_>, _>>()?;
            method_call(receiver, name, generic.as_deref(), &args).map_err(at)
        }
    }
}

fn path_value(scope: &Scope, path: &[String]) -> Result<Value, String> {
    if let [name] = path {
        if let Some(value) = scope.get(name) {
            return Ok(value.clone());
        }
        if name == "None" {
            return Ok(Value::Unit);
        }
        if name.starts_with(char::is_lowercase) {
            return Err(format!("no variable `{name}` here"));
        }
    }
    Ok(Value::Path(path.to_vec()))
}

fn static_call(path: &[String], args: &[Value]) -> Result<Value, String> {
    let names: Vec<&str> = path.iter().map(String::as_str).collect();
    match names.as_slice() {
        ["Some"] => {
            arity(args, 1)?;
            Ok(args[0].clone())
        }
        ["Color", "hex"] => {
            arity(args, 1)?;
            let hex = String::from_value(&args[0])?;
            check_hex(&hex)?;
            Ok(Value::Color(UIColor::Plain(Color::hex(&hex))))
        }
        ["DynamicColor", "new"] => {
            arity(args, 2)?;
            let light = Color::from_value(&args[0])?;
            let dark = Color::from_value(&args[1])?;
            Ok(Value::Color(UIColor::Dynamic(DynamicColor::new(light, dark))))
        }
        [owner, "new"] if args.is_empty() => {
            let own = registry::make_view(owner).ok_or_else(|| format!("no view type `{owner}`"))?;
            Ok(fresh(own))
        }
        [owner, name] => {
            let call = registry::static_call(owner, name)
                .ok_or_else(|| format!("`{owner}::{name}` is no call a design knows"))?;
            call(args)
        }
        _ => Err(format!("`{}` is no call a design knows", path.join("::"))),
    }
}

fn check_hex(hex: &str) -> Result<(), String> {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if matches!(digits.len(), 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(format!(
            "`{hex}` is no color, write 6 or 8 hex digits like \"#1C1C1E\""
        ))
    }
}

fn method_call(receiver: Value, name: &str, generic: Option<&str>, args: &[Value]) -> Result<Value, String> {
    match &receiver {
        Value::View(_) | Value::Fresh(_) => view_call(receiver, name, generic, args),
        Value::Placer(view) => {
            if let Some(result) = placer::call(*view, name, args) {
                result?;
                return Ok(receiver);
            }
            let call =
                registry::call("Placer", name).ok_or_else(|| format!("`place()` has no call `{name}`"))?;
            call(&receiver, args)?;
            Ok(receiver)
        }
        Value::Event(view, field) => {
            if !matches!(name, "val" | "sub") {
                return Err(format!("an event takes `val` or `sub`, not `{name}`"));
            }
            arity(args, 1)?;
            let closure = closure_of(&args[0])?;
            let owner = registry::type_name(*view).ok_or("this view has no events a design knows")?;
            let event =
                registry::event(owner, field).ok_or_else(|| format!("`{owner}` has no event `{field}`"))?;
            event(&Value::View(*view), closure)?;
            Ok(Value::Unit)
        }
        other => Err(format!("{} has no call `{name}`", other.kind())),
    }
}

fn view_call(receiver: Value, name: &str, generic: Option<&str>, args: &[Value]) -> Result<Value, String> {
    let view = receiver.view().ok_or("no view")?;
    match name {
        "add_view" => {
            arity(args, 0)?;
            let type_name =
                generic.ok_or("`add_view` names the type of the view, like `add_view::<Label>()`")?;
            let own = registry::make_view(type_name).ok_or_else(|| format!("no view type `{type_name}`"))?;
            Ok(Value::View(view.add_subview(own)))
        }
        "add_subview" => {
            arity(args, 1)?;
            let own = Own::<dyn View>::from_value(&args[0])?;
            Ok(Value::View(view.add_subview(own)))
        }
        "place" => {
            arity(args, 0)?;
            Ok(Value::Placer(view))
        }
        _ => {
            let owner = registry::type_name(view);
            let call = owner
                .and_then(|owner| registry::call(owner, name))
                .or_else(|| registry::call("*", name))
                .ok_or_else(|| format!("`{}` has no call `{name}`", owner.unwrap_or("this view")))?;
            let result = call(&receiver, args)?;
            Ok(if matches!(result, Value::Unit) {
                receiver
            } else {
                result
            })
        }
    }
}
