//! 完全なソースと編集中のソースの文書解析・補完。
//!
//! [`analyze`] は宣言、参照、診断、スコープを返す。[`completion`] はカーソル位置の
//! 候補・置換範囲・シグネチャを定義する。字句走査と厳密な検証は lang と共有する。
//!
//! # 不変条件
//!
//! - 範囲は解析時に借用したソース上の半開 UTF-8 バイト範囲である。
//! - 完全で有効なソースは診断を返さない。不完全なソースは後続の宣言やブロックに
//!   回復し、曖昧なスコープでは確実な候補に絞る。
//! - ワークスペース外のクレートに依存しない。式の推論でも frame の演算を使い、
//!   入力上限は ABI と共有する。

use scriptsaber_abi::MAX_SOURCE_BYTES;
use std::{collections::HashSet, ops::Range};

use scriptsaber_model::ValueType;

use scriptsaber_lang::{
    Diagnostic,
    editor::{Token, TokenKind, tokens},
    open,
};

pub mod completion;
mod document;
mod expression;
mod literal;

pub use literal::{EditableLiteral, LiteralValue};

use expression::Infer;

/// A region with its own source-order bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Blade,
    Grip,
    Trail,
    Particles,
    Adjust,
    Frame,
    Condition,
}

impl Scope {
    fn is_frame_expression(self) -> bool {
        matches!(self, Self::Frame | Self::Condition)
    }
}

/// One independent error in the current document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisDiagnostic {
    /// Zero-based, half-open UTF-8 byte range in the original source.
    /// An empty range puts the diagnostic between tokens or at the end of input.
    pub range: Range<usize>,
    /// One-based line, treating LF, CRLF and CR as line endings.
    pub line: usize,
    /// One-based column in Unicode scalar values, excluding a leading BOM.
    pub column: usize,
    /// Description of the problem.
    pub message: String,
}

/// A named `let`, `param` or `event` declaration recovered from the current document.
#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    /// The source spelling of the name.
    pub name: String,
    /// Half-open UTF-8 byte range of the name token.
    pub range: Range<usize>,
    /// Half-open UTF-8 byte range of the value (excluding `.onFrame`),
    /// parameter default or event condition (excluding `when`).
    pub expression: Range<usize>,
    /// Its inferred type, when available.
    pub value_type: ValueType,
    /// The scope containing the declaration.
    pub scope: Scope,
    /// Byte position where a `delete` or `merge` consumes this binding.
    pub deleted_at: Option<usize>,
    on_frame: bool,
    owner: Option<usize>,
    value: Option<f64>,
    parameter: bool,
}

/// One use of a name that could be resolved to its declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// Half-open UTF-8 byte range of the name at the use site.
    pub range: Range<usize>,
    /// Half-open UTF-8 byte range of the declaration's name.
    pub declaration: Range<usize>,
}

struct Block {
    body: Range<usize>,
    scope: Option<Scope>,
    ambiguous_at: Option<usize>,
    parent: Option<usize>,
    receiver: Option<ValueType>,
}

/// Analysis of one borrowed source version. All ranges refer to [`Self::source`].
pub struct Analysis<'a> {
    source: &'a str,
    tokens: Vec<Token<'a>>,
    diagnostics: Vec<AnalysisDiagnostic>,
    declarations: Vec<Declaration>,
    references: Vec<Reference>,
    editable_literals: Vec<EditableLiteral>,
    blocks: Vec<Block>,
    statements: Vec<Range<usize>>,
}

/// Analyzes the current source, recovering at subsequent declarations and blocks.
/// The production parser remains authoritative for complete documents.
pub fn analyze(source: &str) -> Analysis<'_> {
    let oversized = source.len() > MAX_SOURCE_BYTES;
    let mut analysis = Analysis {
        source,
        tokens: if oversized {
            Vec::new()
        } else {
            tokens(source).collect()
        },
        diagnostics: Vec::new(),
        declarations: Vec::new(),
        references: Vec::new(),
        editable_literals: Vec::new(),
        blocks: Vec::new(),
        statements: Vec::new(),
    };
    if oversized {
        analysis.diagnostics.push(make_diagnostic(
            source,
            0..0,
            format!("source exceeds the {}-byte limit", MAX_SOURCE_BYTES),
        ));
        return analysis;
    }
    let strict = open(source.as_bytes());
    let mut result = document::parse(source, &analysis.tokens);
    if let Err(diagnostic) = strict {
        result.reconcile_strict(diagnostic, source, &analysis.tokens);
        analysis.diagnostics = result.diagnostics(source);
    }
    analysis.declarations = result.declarations;
    analysis.references = result.references;
    analysis.editable_literals = result.editable_literals;
    analysis
        .editable_literals
        .sort_by_key(|value| value.range.start);
    analysis.blocks = result.blocks;
    analysis.statements = result.statements;
    analysis
}

impl Analysis<'_> {
    /// The original UTF-8 document.
    pub fn source(&self) -> &str {
        self.source
    }

    /// UTF-8 ranges of metadata blocks, including malformed blocks.
    pub fn metadata_ranges(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.tokens
            .iter()
            .filter(|token| matches!(token.kind, TokenKind::Metadata { .. }))
            .map(|token| token.range.clone())
    }

    /// Independent problems in source order. A complete, valid source yields none.
    pub fn diagnostics(&self) -> &[AnalysisDiagnostic] {
        &self.diagnostics
    }

    /// Declarations whose names and scopes could be determined, in source order.
    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    /// Resolved uses of declarations in this source version.
    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    /// Editable literals in source order.
    pub fn editable_literals(&self) -> &[EditableLiteral] {
        &self.editable_literals
    }

    /// The editable literal containing a zero-based UTF-8 byte position.
    pub fn editable_literal_at(&self, offset: usize) -> Option<&EditableLiteral> {
        if !self.source.is_char_boundary(offset) {
            return None;
        }
        let index = self
            .editable_literals
            .partition_point(|value| value.range.end <= offset);
        self.editable_literals
            .get(index)
            .filter(|value| value.range.contains(&offset))
    }

    /// The scope at a UTF-8 cursor boundary, if the document establishes it.
    pub fn scope_at(&self, offset: usize) -> Option<Scope> {
        scope_context(self.source, &self.blocks, offset).map(|(scope, _)| scope)
    }

    /// In-scope, typed bindings, with shadowed and deleted names removed.
    pub fn visible_declarations(&self, offset: usize) -> impl Iterator<Item = &Declaration> {
        self.visible_bindings(offset, false)
    }

    fn visible_bindings(
        &self,
        offset: usize,
        globals_only: bool,
    ) -> impl Iterator<Item = &Declaration> {
        let context = scope_context(self.source, &self.blocks, offset);
        let mut seen = HashSet::new();
        self.declarations.iter().rev().filter(move |binding| {
            context.is_some_and(|(scope, owner)| {
                scope != Scope::Adjust
                    && (!globals_only || binding.scope == Scope::Global)
                    && visible_in(binding, owner, offset, &self.blocks)
            }) && seen.insert(binding.name.as_str())
                && binding.value_type != ValueType::Unknown
        })
    }

    fn statement_start(&self, offset: usize) -> usize {
        self.statement_at(offset)
            .map_or(offset, |statement| statement.start)
    }

    fn statement_at(&self, offset: usize) -> Option<&Range<usize>> {
        self.statements
            .iter()
            .rev()
            .find(|statement| statement.start <= offset && offset <= statement.end)
    }

    fn expression_type(&self, tokens: &[&Token<'_>], offset: usize) -> ValueType {
        let Some((scope, owner)) = scope_context(self.source, &self.blocks, offset) else {
            return ValueType::Unknown;
        };
        Infer::new(
            tokens,
            offset,
            scope,
            owner,
            &self.declarations,
            &self.blocks,
        )
        .finish()
        .map_or(ValueType::Unknown, |value| value.ty)
    }
}

fn scope_context(source: &str, blocks: &[Block], offset: usize) -> Option<(Scope, Option<usize>)> {
    if !source.is_char_boundary(offset) {
        return None;
    }
    match blocks
        .iter()
        .enumerate()
        .rfind(|(_, block)| block.body.start <= offset && offset <= block.body.end)
    {
        Some((_, block)) if block.ambiguous_at.is_some_and(|start| offset >= start) => None,
        Some((owner, block)) => block.scope.map(|scope| (scope, Some(owner))),
        None => Some((Scope::Global, None)),
    }
}

fn visible(binding: &Declaration, owner: Option<usize>, offset: usize) -> bool {
    binding.expression.end <= offset
        && (binding.owner == owner || binding.owner.is_none())
        && binding.deleted_at.is_none_or(|end| end > offset)
}

fn visible_in(
    binding: &Declaration,
    owner: Option<usize>,
    offset: usize,
    blocks: &[Block],
) -> bool {
    visible(binding, owner, offset)
        || owner
            .and_then(|owner| blocks[owner].parent)
            .is_some_and(|parent| {
                binding.owner == Some(parent)
                    && visible(binding, Some(parent), offset)
                    && matches!(
                        binding.value_type,
                        ValueType::Number(_) | ValueType::EventHistory | ValueType::Unknown
                    )
            })
}

fn make_diagnostic(source: &str, range: Range<usize>, message: String) -> AnalysisDiagnostic {
    let location = Diagnostic::at(&source[..range.start], message);
    AnalysisDiagnostic {
        range,
        line: location.line,
        column: location.column,
        message: location.message,
    }
}
