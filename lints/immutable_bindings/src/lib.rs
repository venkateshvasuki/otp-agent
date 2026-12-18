#![feature(rustc_private)]

extern crate rustc_ast;
extern crate rustc_errors;
extern crate rustc_span;

use rustc_ast::ast::{ByRef, Item, ItemKind, Mutability, Pat, PatKind};
use rustc_errors::DiagDecorator;
use rustc_lint::{EarlyContext, EarlyLintPass, LintContext};
use rustc_span::Span;

dylint_linting::impl_pre_expansion_lint! {
    /// ### What it does
    ///
    /// Forbids mutable variable bindings (`mut` in `let`, parameters, match arms,
    /// and closures) and mutable statics (`static mut`).
    ///
    /// ### Why is this bad?
    ///
    /// This repository uses immutable values and functional programming only.
    ///
    /// ### Example
    ///
    /// ```rust
    /// let mut count = 0;
    /// count += 1;
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust
    /// let count = 1;
    /// ```
    pub IMMUTABLE_BINDINGS,
    Deny,
    "mutable bindings and `static mut` are forbidden; use immutable values and functional transforms",
    ImmutableBindings::default()
}

#[derive(Default)]
pub struct ImmutableBindings;

impl EarlyLintPass for ImmutableBindings {
    fn check_pat(&mut self, cx: &EarlyContext<'_>, pat: &Pat) {
        if let PatKind::Ident(mode, ident, _) = &pat.kind {
            let is_mutable =
                mode.1 == Mutability::Mut || matches!(mode.0, ByRef::Yes(_, Mutability::Mut));
            if is_mutable {
                emit(
                    cx,
                    pat.span,
                    format!(
                        "mutable binding `{ident}` is forbidden; use an immutable binding and functional transforms"
                    ),
                );
            }
        }
    }

    fn check_item(&mut self, cx: &EarlyContext<'_>, item: &Item) {
        if let ItemKind::Static(static_item) = &item.kind {
            if static_item.mutability == Mutability::Mut {
                emit(cx, item.span, "`static mut` is forbidden".to_string());
            }
        }
    }
}

fn emit(cx: &EarlyContext<'_>, span: Span, message: String) {
    cx.emit_span_lint(
        IMMUTABLE_BINDINGS,
        span,
        DiagDecorator(|diag| {
            diag.primary_message(message);
        }),
    );
}
