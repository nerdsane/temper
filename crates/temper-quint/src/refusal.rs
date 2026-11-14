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
    VerifierNotShipped,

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

    GeneratedPartMissing,
    GeneratedPartDiffers,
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
}

/*@ } @*/

impl Reason {
    pub fn instead(self) -> Option<&'static str> {
        matches!(self, Self::AllOutsideTheWrapper)
            .then_some("join a guard's or a helper's conditions with `and { }`: `all { }` is the generated wrapper's")
    }
}

impl From<LimitReached> for Reason {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}
