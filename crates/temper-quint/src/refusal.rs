use alloc::format;
use alloc::string::{String, ToString};

use temper_ir::errors::LimitReached;
use temper_ir::values::Name;
use temper_quint_parser::{Location, ParseError, ParseErrorKind, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub location: Location,
    pub reason: Reason,
    pub naming: Option<Name>,
}

impl Refusal {
    pub fn at(text: &str, span: Span, reason: Reason, named: &str) -> Self {
        Self {
            location: span.location(text),
            reason,
            naming: Name::parse(named).ok(),
        }
    }

    pub fn plain(text: &str, span: Span, reason: Reason) -> Self {
        Self {
            location: span.location(text),
            reason,
            naming: None,
        }
    }

    /// Plain-language explanation for common refusals, before the raw reason.
    pub fn plain_words(&self) -> Option<String> {
        let named = self.naming.as_ref().map(Name::as_str);
        if let Reason::TypeMismatch { expected, found } = self.reason {
            return Some(format!(
                "type mismatch: expected {}, found {}",
                expected.plain_words(),
                found.plain_words()
            ));
        }
        if matches!(self.reason, Reason::UnknownName) {
            return Some(match named {
                Some(name) => format!("unknown name `{name}` (not declared or imported in this module)"),
                None => "unknown name (not declared or imported in this module)".to_string(),
            });
        }
        if matches!(self.reason, Reason::LabelsDiffer) {
            return Some(match named {
                Some(name) => format!("record fields or sum variants do not match at `{name}`"),
                None => "record fields or sum variants do not match (missing, extra, or different labels)".to_string(),
            });
        }
        if matches!(self.reason, Reason::MoveInputNotARecord) {
            return Some(match named {
                Some(name) => {
                    format!("move input `{name}` must be a record type (`{{ ... }}` or an alias to one) or `NoInput`")
                }
                None => "move input must be a record type (`{ ... }` or an alias to one) or `NoInput`".to_string(),
            });
        }
        if matches!(self.reason, Reason::UnknownType) {
            return Some(match named {
                Some(name) => format!("unknown type `{name}` (not declared or imported in this module)"),
                None => "unknown type (not declared or imported in this module)".to_string(),
            });
        }
        if matches!(self.reason, Reason::Cyclic) {
            return Some(match named {
                Some(name) => format!("cyclic type or definition `{name}`"),
                None => "cyclic type or definition".to_string(),
            });
        }
        if matches!(self.reason, Reason::AllOutsideTheWrapper) {
            return Some(
                "used `all { }` outside the generated wrapper; instead, join a guard's or a helper's conditions with `and { }`"
                    .to_string(),
            );
        }
        if let Reason::Parse(kind) = self.reason {
            return Some(format!("syntax error: {kind}"));
        }
        None
    }
}

impl From<ParseError> for Refusal {
    fn from(error: ParseError) -> Self {
        Self {
            location: error.location,
            reason: Reason::Parse(error.kind),
            naming: None,
        }
    }
}

/*@ data { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeWord {
    Int,
    Bool,
    Str,
    Variable,
    Constant,
    Set,
    List,
    Map,
    Tuple,
    Record,
    Sum,
    Operator,
    Time,
    Millis,
    Id,
    ForeignId,
    User,
    Principal,
    Cause,
    Blob,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Parse(ParseErrorKind),

    AuthoredVariable,
    AuthoredInit,
    AuthoredStep,
    ActionOutsideTheTemplate,
    AuthoredAssignment,
    AnyInsideAnAction,
    AllOutsideTheWrapper,
    NondetOutsideTheWrapper,
    OneOfOutsideTheWrapper,
    TemporalOperator,
    RawFairness,
    Assumption,
    Constant,
    UninterpretedType,
    InstanceOfAModule,
    Export,
    ImportFromOutsideTheBundle,
    ImportForm,
    NotFullyTyped,
    NotPure,
    NotARule,
    Destructuring,
    DefinitionWithNoBody,
    OperatorNotClosed,
    OpaqueConstructor,
    Tuple,
    Power,
    ReadsATable,
    TransitionInsideOneStep,

    TypeMismatch {
        expected: TypeWord,
        found: TypeWord,
    },
    OrderingOrArithmeticOnAnId,
    LabelsDiffer,
    InfiniteType,
    WrongArgumentCount,
    AnnotationTooGeneral,
    UnknownName,
    UnknownType,
    UnknownModule,
    RepeatedName,
    RedefinesBuiltin,
    Cyclic,
    ModeMismatch,
    FormNotTyped,
    DependsOnARefusedDefinition,
    Limit(LimitReached),

    MarkerMisplaced,

    MissingDeclaration,
    ModuleOrder,
    UnusedDeclaration,
    NotLiteral,
    TypeNotInTheIr,
    BareId,
    GuardNotAChain,
    ApplyNotAMove,
    NextNotAView,
    FollowOnNotLiteral,
    MoveValueNotLiteral,
    AmbiguousMove,
    MoveNotLowerCase,
    OwnIdRead,
    /// `parent_of` of anything but the move's own id, or in a move of a type with no parent (decision 204 (c)).
    ParentOfOutsideAChild,
    /// A module call's input is neither its contract's input type nor the variant of its record's `Ask` whose payload
    /// is, so no call of it could be given its declared input (DST findings 195).
    ModuleInputNotItsContract,
    MadeIdNotOwnOrMinted,
    MintedIdOutsideAMake,
    WholeInputRead,
    WholeContextRead,
    FieldOfNoRecord,
    DurationNotLiteral,
    IntegerTooLarge,
    NotAName,
    NotAHash,
    ValueOutOfRange,
    SentenceNotLiteral,
    NotATable,
    FunctionNotLiteral,
    /// A move's input annotation resolves to neither a closed record type nor `NoInput`.
    MoveInputNotARecord,
}

/*@ } @*/

impl TypeWord {
    pub const fn plain_words(self) -> &'static str {
        match self {
            Self::Int => "an integer",
            Self::Bool => "a boolean",
            Self::Str => "a string",
            Self::Variable => "a type variable",
            Self::Constant => "an abstract type",
            Self::Set => "a set",
            Self::List => "a list",
            Self::Map => "a map",
            Self::Tuple => "a tuple",
            Self::Record => "a record",
            Self::Sum => "a sum type",
            Self::Operator => "an operator",
            Self::Time => "a Time",
            Self::Millis => "a Millis duration",
            Self::Id => "an Id",
            Self::ForeignId => "a ForeignId",
            Self::User => "a User",
            Self::Principal => "a Principal",
            Self::Cause => "a Cause",
            Self::Blob => "a Blob",
        }
    }
}

/// Where a refusal's bundle location falls in a spec: either in the app's own authored lines (counted excluding
/// Temper's `// temper:generated` blocks) or inside a generated block written by Temper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocatedLine<'a> {
    Authored {
        line: usize,
        column: usize,
        source: &'a str,
    },
    Generated {
        module: Option<&'a str>,
        bundle_line: usize,
        column: usize,
        source: &'a str,
    },
}

pub fn locate_in_spec(text: &str, location: Location) -> Option<LocatedLine<'_>> {
    if location.line == 0 {
        return None;
    }
    let mut current_module: Option<&str> = None;
    let mut in_generated = false;
    let mut authored_line = 0_usize;
    for (zero_based, raw_line) in text.lines().enumerate() {
        let bundle_line = zero_based.saturating_add(1);
        let trimmed = raw_line.trim();
        if trimmed == crate::GENERATED_BEGIN {
            in_generated = true;
        }
        if bundle_line == location.line {
            return Some(if in_generated {
                LocatedLine::Generated {
                    module: current_module,
                    bundle_line,
                    column: location.column,
                    source: trimmed,
                }
            } else {
                LocatedLine::Authored {
                    line: authored_line.saturating_add(1),
                    column: location.column,
                    source: trimmed,
                }
            });
        }
        if !in_generated {
            authored_line = authored_line.saturating_add(1);
            if let Some(rest) = trimmed.strip_prefix("module ") {
                current_module = rest
                    .split(|ch: char| ch.is_whitespace() || ch == '{')
                    .next()
                    .filter(|name| !name.is_empty());
            }
        }
        if trimmed == crate::GENERATED_END {
            in_generated = false;
        }
    }
    None
}

impl Reason {
    pub fn instead(self) -> Option<&'static str> {
        if matches!(self, Self::AllOutsideTheWrapper) {
            return Some(
                "join a guard's or a helper's conditions with `and { }`: `all { }` is the generated wrapper's",
            );
        }
        if matches!(self, Self::MoveInputNotARecord) {
            return Some("give the move a record input (`{ ... }` or an alias to one) or `NoInput`");
        }
        None
    }
}

impl From<LimitReached> for Reason {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}
