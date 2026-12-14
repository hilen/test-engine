use std::fmt;

use proc_macro2::Span;
use syn::{
    Block, Expr as SynExpr, ExprClosure, Lit, Member, Pat, Path, RangeLimits, Stmt as SynStmt, UnOp,
    parse::Parser, spanned::Spanned,
};

/// What is wrong with a design and where, the line and the column count
/// from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignError {
    pub line:    usize,
    pub column:  usize,
    pub message: String,
}

impl DesignError {
    pub(crate) fn at(span: Span, message: impl Into<String>) -> Self {
        let start = span.start();
        Self {
            line:    start.line,
            column:  start.column + 1,
            message: message.into(),
        }
    }

    pub(crate) fn line(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            column: 0,
            message: message.into(),
        }
    }
}

impl fmt::Display for DesignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for DesignError {}

#[derive(Debug, Clone)]
pub(crate) struct Stmt {
    pub(crate) kind: StmtKind,
}

#[derive(Debug, Clone)]
pub(crate) enum StmtKind {
    Let(String, Expr),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub(crate) struct Expr {
    pub(crate) line: usize,
    pub(crate) kind: ExprKind,
}

#[derive(Debug, Clone)]
pub(crate) enum ExprKind {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Path(Vec<String>),
    Call {
        path: Vec<String>,
        args: Vec<Expr>,
    },
    Method {
        receiver: Box<Expr>,
        name:     String,
        generic:  Option<String>,
        args:     Vec<Expr>,
    },
    Field {
        base: Box<Expr>,
        name: String,
    },
    List(Vec<Expr>),
    /// `start..end` or `start..=end`, of whole numbers.
    Range {
        start:     Box<Expr>,
        end:       Box<Expr>,
        inclusive: bool,
    },
    Closure {
        params: Vec<String>,
        body:   Vec<Stmt>,
    },
    Neg(Box<Expr>),
}

pub(crate) fn parse(source: &str) -> Result<Vec<Stmt>, DesignError> {
    let stmts = Block::parse_within
        .parse_str(source)
        .map_err(|error| DesignError::at(error.span(), error.to_string()))?;
    stmts.iter().map(stmt).collect()
}

fn stmt(stmt: &SynStmt) -> Result<Stmt, DesignError> {
    let kind = match stmt {
        SynStmt::Local(local) => {
            let name = binding(&local.pat)?;
            let Some(init) = &local.init else {
                return Err(DesignError::at(local.span(), "a `let` needs a value"));
            };
            if let Some((_, diverge)) = &init.diverge {
                return Err(DesignError::at(
                    diverge.span(),
                    "`let else` is not part of a design",
                ));
            }
            StmtKind::Let(name, expr(&init.expr)?)
        }
        SynStmt::Expr(inner, _) => StmtKind::Expr(expr(inner)?),
        SynStmt::Item(item) => {
            return Err(DesignError::at(
                item.span(),
                "items like `fn`, `struct` or `use` are not part of a design",
            ));
        }
        SynStmt::Macro(mac) => return Err(DesignError::at(mac.span(), "macros are not part of a design")),
    };
    Ok(Stmt { kind })
}

fn binding(pat: &Pat) -> Result<String, DesignError> {
    match pat {
        Pat::Ident(ident) => Ok(ident.ident.to_string()),
        Pat::Type(typed) => binding(&typed.pat),
        Pat::Wild(_) => Ok("_".to_string()),
        other => Err(DesignError::at(
            other.span(),
            "a `let` or a closure names 1 variable",
        )),
    }
}

fn expr(inner: &SynExpr) -> Result<Expr, DesignError> {
    let line = inner.span().start().line;
    let not_part = |what: &str| {
        Err(DesignError::at(
            inner.span(),
            format!("{what} not part of a design"),
        ))
    };
    let kind = match inner {
        SynExpr::Lit(lit) => literal(&lit.lit)?,
        SynExpr::Path(path) => {
            if path.qself.is_some() {
                return not_part("a qualified path is");
            }
            ExprKind::Path(segments(&path.path)?)
        }
        SynExpr::Call(call) => {
            let SynExpr::Path(func) = &*call.func else {
                return not_part("calling something that is no path like `Color::hex` is");
            };
            ExprKind::Call {
                path: segments(&func.path)?,
                args: call.args.iter().map(expr).collect::<Result<_, _>>()?,
            }
        }
        SynExpr::MethodCall(call) => {
            let generic = match &call.turbofish {
                None => None,
                Some(turbofish) => {
                    let mut types = turbofish.args.iter().map(|argument| match argument {
                        syn::GenericArgument::Type(syn::Type::Path(path)) => {
                            path.path.segments.last().map(|segment| segment.ident.to_string())
                        }
                        _ => None,
                    });
                    match (types.next().flatten(), types.next()) {
                        (Some(name), None) => Some(name),
                        _ => return not_part("a turbofish that does not name 1 view type is"),
                    }
                }
            };
            ExprKind::Method {
                receiver: Box::new(expr(&call.receiver)?),
                name: call.method.to_string(),
                generic,
                args: call.args.iter().map(expr).collect::<Result<_, _>>()?,
            }
        }
        SynExpr::Field(field) => {
            let Member::Named(name) = &field.member else {
                return not_part("a tuple field is");
            };
            ExprKind::Field {
                base: Box::new(expr(&field.base)?),
                name: name.to_string(),
            }
        }
        SynExpr::Array(array) => ExprKind::List(array.elems.iter().map(expr).collect::<Result<_, _>>()?),
        SynExpr::Tuple(tuple) => ExprKind::List(tuple.elems.iter().map(expr).collect::<Result<_, _>>()?),
        SynExpr::Range(range) => {
            let (Some(start), Some(end)) = (&range.start, &range.end) else {
                return not_part("a range with no start or no end is");
            };
            ExprKind::Range {
                start:     Box::new(expr(start)?),
                end:       Box::new(expr(end)?),
                inclusive: matches!(range.limits, RangeLimits::Closed(_)),
            }
        }
        SynExpr::Paren(paren) => return expr(&paren.expr),
        SynExpr::Group(group) => return expr(&group.expr),
        SynExpr::Reference(reference) => return expr(&reference.expr),
        SynExpr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => {
            ExprKind::Neg(Box::new(expr(&unary.expr)?))
        }
        SynExpr::Closure(closure) => closure_kind(closure)?,
        SynExpr::Macro(_) => return not_part("a macro like `format!` is"),
        SynExpr::ForLoop(_) | SynExpr::While(_) | SynExpr::Loop(_) => return not_part("a loop is"),
        SynExpr::If(_) => return not_part("`if` is"),
        SynExpr::Match(_) => return not_part("`match` is"),
        SynExpr::Binary(_) | SynExpr::Unary(_) => return not_part("math is"),
        SynExpr::Struct(_) => return not_part("a struct value like `Shadow { .. }` is"),
        _ => return not_part("this expression is"),
    };
    Ok(Expr { line, kind })
}

fn closure_kind(closure: &ExprClosure) -> Result<ExprKind, DesignError> {
    let params = closure.inputs.iter().map(binding).collect::<Result<Vec<_>, _>>()?;
    let body = match &*closure.body {
        SynExpr::Block(block) => block.block.stmts.iter().map(stmt).collect::<Result<Vec<_>, _>>()?,
        other => vec![Stmt {
            kind: StmtKind::Expr(expr(other)?),
        }],
    };
    Ok(ExprKind::Closure { params, body })
}

fn literal(lit: &Lit) -> Result<ExprKind, DesignError> {
    let number_error = |error: syn::Error| DesignError::at(lit.span(), error.to_string());
    Ok(match lit {
        Lit::Str(text) => ExprKind::Str(text.value()),
        Lit::Int(int) => ExprKind::Int(int.base10_parse().map_err(number_error)?),
        Lit::Float(float) => ExprKind::Float(float.base10_parse().map_err(number_error)?),
        Lit::Bool(value) => ExprKind::Bool(value.value),
        other => {
            return Err(DesignError::at(
                other.span(),
                "this literal is not part of a design",
            ));
        }
    })
}

fn segments(path: &Path) -> Result<Vec<String>, DesignError> {
    path.segments
        .iter()
        .map(|segment| {
            if segment.arguments.is_empty() {
                Ok(segment.ident.to_string())
            } else {
                Err(DesignError::at(
                    segment.span(),
                    "generic arguments on a path are not part of a design",
                ))
            }
        })
        .collect()
}
