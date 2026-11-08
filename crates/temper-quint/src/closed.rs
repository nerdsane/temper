//! The closed operators (S-IR-02): the skin lowers these and refuses every other, and the library file lists
//! exactly these, which `checks/49-quint-skin` holds.

/// Quint's own names for what the skin lowers, and the library's.
pub const OPERATORS: [&str; 74] = [
    "and", "or", "not", "implies", "iff", "eq", "neq", "if", "match", "iadd", "isub", "imul", "idiv", "imod", "iuminus",
    "ilt", "ilte", "igt", "igte", "Set", "contains", "in", "union", "intersect", "exclude", "subseteq", "size", "filter",
    "map", "forall", "exists", "fold", "List", "nth", "append", "concat", "head", "tail", "length", "select", "foldl",
    "Map", "keys", "get", "put", "set", "setBy", "mapBy", "field", "with", "after", "between", "milliseconds", "seconds",
    "minutes", "hours", "whole_days", "format", "as_text", "child_id", "person_of", "acting_for", "created_at",
    "updated_at", "cron_next", "is_person", "is_agent", "is_app", "is_platform", "is_anonymous", "by_request",
    "by_timer", "by_intent", "by_message",
];

/// More of the library's: the causes left, and the forms of guards and rules.
pub const FORMS: [&str; 8] = [
    "by_module_answer", "by_effect_answer", "require", "rule", "rule_proved", "step_rule", "leads_to", "leads_to_by",
];

/// Library definitions only the generated part may call.
pub const WRAPPER_ONLY: [&str; 9] = [
    "children_of",
    "written_over",
    "child_of",
    "wrapper_ids",
    "wrapper_times",
    "wrapper_spans",
    "wrapper_users",
    "wrapper_blobs",
    "wrapper_foreign_ids",
];

/// Is this one of the library's or Quint's operators the skin lowers?
pub fn is_closed(name: &str) -> bool {
    OPERATORS.contains(&name) || FORMS.contains(&name)
}
