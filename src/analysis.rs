//! Source analysis for editing complete or incomplete ScriptSaber documents.

use std::{collections::HashSet, ops::Range};

use crate::{Diagnostic, open};

pub mod completion;
mod document;
mod expression;
mod token;

use expression::Infer;
use token::{Token, TokenKind};
pub(crate) use token::{missing_before_statement, token_span, top_level_words};

/// The physical dimension of a numeric value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    Scalar,
    Length,
    Angle,
    Time,
    Speed,
}

impl Dimension {
    pub(crate) fn usable_in_frame(self) -> bool {
        self != Self::Angle
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Scalar => "unitless number",
            Self::Length => "length",
            Self::Angle => "angle",
            Self::Time => "time",
            Self::Speed => "speed",
        }
    }

    pub(crate) fn multiply(self, rhs: Self) -> Option<Self> {
        match (self, rhs) {
            (Self::Scalar, other) | (other, Self::Scalar) => Some(other),
            _ => None,
        }
    }

    pub(crate) fn divide(self, rhs: Self) -> Option<Self> {
        match (self, rhs) {
            (other, Self::Scalar) => Some(other),
            (left, right) if left == right => Some(Self::Scalar),
            (Self::Length, Self::Time) => Some(Self::Speed),
            _ => None,
        }
    }
}

/// A type known at an editing position. `Unknown` defers type-dependent advice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Unknown,
    Path2,
    ClosedPath2,
    Mesh,
    Material,
    Noise,
    Color,
    Bool,
    ColorTexture,
    NormalTexture,
    Number(Dimension),
    TextureNamespace,
    Point2,
    ColorPair,
    Axis,
    BendAxis,
    MirrorAxis,
    Pivot,
    Saber,
    Events,
    Event,
    EventHistory,
    Context,
    FrameMesh,
    FrameTrail,
    Trail,
}

impl ValueType {
    /// A short English description used in diagnostics and argument hints.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "unknown value",
            Self::Path2 => "open path2",
            Self::ClosedPath2 => "closed path2",
            Self::Mesh => "mesh",
            Self::Material => "material",
            Self::Noise => "noise",
            Self::Color => "color",
            Self::Bool => "boolean",
            Self::ColorTexture => "color texture",
            Self::NormalTexture => "normal texture",
            Self::Number(dimension) => dimension.label(),
            Self::TextureNamespace => "texture namespace",
            Self::Point2 => "point with two length coordinates",
            Self::ColorPair => "pair of colors",
            Self::Axis => "UV axis",
            Self::BendAxis => "bend axis",
            Self::MirrorAxis => "mirror axis",
            Self::Pivot => "rotation pivot",
            Self::Saber => "saber input",
            Self::Events => "events",
            Self::Event => "event kind",
            Self::EventHistory => "event history",
            Self::Context => "color context",
            Self::FrameMesh => "frame mesh",
            Self::FrameTrail => "frame trail",
            Self::Trail => "trail",
        }
    }
}

/// A region with its own source-order bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Blade,
    Grip,
    Trail,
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

/// A named `let` declaration recovered from the current document.
#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    /// The source spelling of the name.
    pub name: String,
    /// Half-open UTF-8 byte range of the name token.
    pub range: Range<usize>,
    /// Half-open UTF-8 byte range of its right-hand side.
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
    blocks: Vec<Block>,
    statements: Vec<Range<usize>>,
}

/// Analyzes the current source, recovering at subsequent declarations and blocks.
/// The production parser remains authoritative for complete documents.
pub fn analyze(source: &str) -> Analysis<'_> {
    let oversized = source.len() > crate::MAX_SOURCE_BYTES;
    let mut analysis = Analysis {
        source,
        tokens: if oversized {
            Vec::new()
        } else {
            token::lex(source)
        },
        diagnostics: Vec::new(),
        declarations: Vec::new(),
        references: Vec::new(),
        blocks: Vec::new(),
        statements: Vec::new(),
    };
    if oversized {
        analysis.diagnostics.push(make_diagnostic(
            source,
            0..0,
            format!("source exceeds the {}-byte limit", crate::MAX_SOURCE_BYTES),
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

    /// The scope at a UTF-8 cursor boundary, if the document establishes it.
    pub fn scope_at(&self, offset: usize) -> Option<Scope> {
        scope_context(self.source, &self.blocks, offset).map(|(scope, _)| scope)
    }

    /// In-scope, typed bindings, with shadowed and deleted names removed.
    pub fn visible_declarations(&self, offset: usize) -> impl Iterator<Item = &Declaration> {
        let context = scope_context(self.source, &self.blocks, offset);
        let mut seen = HashSet::new();
        self.declarations.iter().rev().filter(move |binding| {
            context.is_some_and(|(scope, owner)| {
                scope != Scope::Adjust && visible_in(binding, owner, offset, &self.blocks)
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
