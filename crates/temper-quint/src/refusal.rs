//! Why a spec is refused: one typed reason at one place in the authored file, holding no text from the
//! file but a parsed name (S-IR-02, C-03). The first such error ends the reading: no warning admits
//! anything, and there is no lenient mode.

use temper_ir::errors::LimitReached;
use temper_ir::values::Name;
use temper_quint_parser::{Location, ParseError, ParseErrorKind, Span};

/// One refusal: what is wrong, which name it is about, if it has one, and its line and column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub location: Location,
    pub reason: Reason,
    pub naming: Option<Name>,
}

impl Refusal {
    /// A refusal at this stretch of this file, about this name, if it is one a name can hold.
    pub fn at(text: &str, span: Span, reason: Reason, named: &str) -> Self {
        Self {
            location: span.location(text),
            reason,
            naming: Name::parse(named).ok(),
        }
    }

    /// A refusal at this stretch of this file, about no name.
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

/// What a type is, for a reason to say which two met. It holds no text from the file.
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

/// The closed set of reasons. Each says what the authored file did, which is what its author has to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Quint's grammar has no place for this.
    Parse(ParseErrorKind),

    // ---- What the Quint skin refuses by its form (S-IR-02)
    AuthoredVariable,
    AuthoredInit,
    AuthoredStep,
    /// An `action` or `run` outside the template. v2's generator writes every action.
    ActionOutsideTheTemplate,
    /// An assignment outside the generated part, a partial one included.
    AuthoredAssignment,
    AnyInsideAnAction,
    /// Quint's `all { }` anywhere but the generated wrapper, a guard or helper's included: Quint takes it there, and
    /// the skin keeps it for the wrapper's actions, so a guard joins its conditions with `and { }`.
    AllOutsideTheWrapper,
    NondetOutsideTheWrapper,
    OneOfOutsideTheWrapper,
    TemporalOperator,
    RawFairness,
    Assumption,
    Constant,
    /// A `type T` with nothing behind it, whose meaning v2 does not enforce.
    UninterpretedType,
    /// An instance of a module: `import M(x = 1).*`.
    InstanceOfAModule,
    Export,
    /// An import of anything but the shipped library and the modules of this file (S-IR-01).
    ImportFromOutsideTheBundle,
    /// `import temper.* from "./temper"` and `import m as m` are the only import forms.
    ImportForm,
    /// A top-level definition with a parameter or a result left without its type.
    NotFullyTyped,
    /// A top-level `def`: the accepted subset has `pure def`, `pure val` and a rule's `val`.
    NotPure,
    /// A top-level `val` that is no rule, or a form of a rule this library does not have.
    NotARule,
    /// `val (a, b) = e` or `val { a, b } = e`.
    Destructuring,
    DefinitionWithNoBody,
    /// An operator the library does not list.
    OperatorNotClosed,
    /// A constructor of a type only the kernel builds.
    OpaqueConstructor,
    /// A tuple: no IR value type holds one.
    Tuple,
    /// `^`: no operator of the IR does this.
    Power,
    /// A guard, an apply or a helper naming a table: each sees only its own actor's typed view.
    ReadsATable,
    /// One action's guard or apply called from another's: a transition raised or eventless inside one step.
    TransitionInsideOneStep,
    /// A route's verifier that the kernel does not ship: declared, it would then be run by nothing.
    VerifierNotShipped,

    // ---- What a type or a name can be (the typechecker, against Quint's)
    TypeMismatch {
        expected: TypeWord,
        found: TypeWord,
    },
    OrderingOrArithmeticOnAnId,
    /// Two rows of fields or variants differ by a label.
    LabelsDiffer,
    /// A type that would have to hold itself.
    InfiniteType,
    /// A call with the wrong number of arguments.
    WrongArgumentCount,
    /// An annotation with a type variable the definition gives one type.
    AnnotationTooGeneral,
    UnknownName,
    UnknownType,
    UnknownModule,
    /// Two declarations of one name in one module, a pasted template's included (S-IR-01).
    RepeatedName,
    /// A name Quint keeps for its own operators.
    RedefinesBuiltin,
    /// A definition or a type that reaches itself.
    Cyclic,
    /// A `pure` definition that reads state, or a `val` or `def` that updates it.
    ModeMismatch,
    /// A form the typechecker does not read, and so refuses.
    FormNotTyped,
    /// This definition reads one that was refused.
    DependsOnARefusedDefinition,
    /// A depth or work limit.
    Limit(LimitReached),

    // ---- The generated part
    GeneratedPartMissing,
    GeneratedPartDiffers,
    /// A marker line that opens or closes nothing, or stands inside a declaration.
    MarkerMisplaced,

    // ---- The declarations
    /// A declaration this module must hold is missing: `Row`, `moves`, `<Name>Id`, a guard, an apply.
    MissingDeclaration,
    /// A file with no app module last, or a record module after it.
    ModuleOrder,
    /// A definition that no form and no other definition reads, whose meaning nothing enforces: a form in a kind of
    /// module that does not read it is one, and so is a wire name for a name nothing declares.
    UnusedDeclaration,
    /// A declaration that is not literal syntax: these are read and never evaluated.
    NotLiteral,
    /// A type no IR value type holds.
    TypeNotInTheIr,
    /// `Id` with nothing to say which record it names: write `<Name>Id`.
    BareId,
    /// A guard that is not a chain of `require`.
    GuardNotAChain,
    /// An apply that is not `{ next: ..., follow: [...] }`.
    ApplyNotAMove,
    /// What a move's next state may not be: a field it can't read off, or another record's.
    NextNotAView,
    /// A follow-on list that is not literal: each follow-on of an action always happens.
    FollowOnNotLiteral,
    /// A move value that names no action, one that arms a timer as another move than the timer fires, or an input that
    /// is not a literal record.
    MoveValueNotLiteral,
    /// A move value, or a move a route, a statement or a mark of the app module names by its Quint name, that two record
    /// modules each declare, so it names no one move: a move is named by its record type and its name (S-IR-05).
    AmbiguousMove,
    /// An action is lower-case, and the move value that names it capitalised.
    MoveNotLowerCase,
    /// The move's own id read other than as a child's parent, or than by `own_id` in a make's id or, as it is, in a
    /// module call's input.
    OwnIdRead,
    /// A make's id that is neither the maker's own id, `own_id(c)` as it is, nor one the kernel mints: an id a field or
    /// the input holds, or one built from anything (S-IR-02, S-WORK-05, decision 191 (p)).
    MadeIdNotOwnOrMinted,
    /// `minted_id` read other than as a make's whole `id`: it says the kernel mints that id, and stands for no value
    /// (decisions 174 and 191 (p)).
    MintedIdOutsideAMake,
    /// The whole input read as a value, and not one key.
    WholeInputRead,
    /// The whole context read as a value, and not `now` or `principal`.
    WholeContextRead,
    /// A field read of what is no declared record.
    FieldOfNoRecord,
    /// A duration that is not a literal count.
    DurationNotLiteral,
    /// An integer past what the loader can hold.
    IntegerTooLarge,
    /// Text that must be a declared name and is not one.
    NotAName,
    /// A hash that is not lower-case hex of a whole number of bytes.
    NotAHash,
    /// A value out of what its form holds, such as a port past 65535.
    ValueOutOfRange,
    /// A rule's or a guard's form with a sentence that is not literal text.
    SentenceNotLiteral,
    /// A rule's every-form over what is not a generated table.
    NotATable,
    /// A function passed where only a literal lambda or a helper's name can go.
    FunctionNotLiteral,
}

/*@ } @*/

impl Reason {
    /// What the author writes instead, where the reason's name alone would leave them guessing: Quint takes these
    /// forms, and the skin does not.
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
