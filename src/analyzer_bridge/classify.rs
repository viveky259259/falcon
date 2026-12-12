//! Rule classes: which Falcon rules and analyzer codes overlap.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleClass {
    Style,
    Type,
    Unused,
    Behavioral,
    Security,
    Other,
}

pub fn falcon_rule_class(rule_id: &str) -> RuleClass {
    let rule = rule_id.to_ascii_lowercase();

    if rule.starts_with("unused-")
        || rule.contains("unused-")
        || rule.contains("dead-code")
        || rule.contains("dead-folder")
    {
        RuleClass::Unused
    } else if rule.contains("hardcoded-credential")
        || rule.contains("credential")
        || rule.contains("secret")
        || rule.contains("token")
        || rule.contains("password")
        || rule.contains("security")
        || rule.contains("vuln")
        || rule.contains("cert")
        || rule.contains("insecure")
        || rule.contains("sql-injection")
    {
        RuleClass::Security
    } else if matches!(
        rule.as_str(),
        "set-state-after-dispose"
            | "dispose-not-called"
            | "unawaited-future-in-build"
            | "fake-mounted-check"
            | "silent-catch"
            | "riverpod-scope-leak"
            | "ensure-dispose-lifecycle"
            | "ensure-stream-subscription-cancel"
            | "avoid-unawaited-futures"
            | "avoid-unnecessary-setstate"
            | "avoid-empty-catch"
            | "avoid-global-state"
            | "prefer-specific-catch-type"
            | "avoid-throw-in-catch"
            | "avoid-throw-in-catch-block"
    ) {
        RuleClass::Behavioral
    } else if rule.contains("dynamic")
        || rule.contains("type")
        || rule.contains("cast")
        || rule.contains("assertion")
        || rule.contains("collection-methods-unrelated-types")
        || rule.contains("collection-methods-with-unrelated-types")
        || rule == "avoid-missing-enum-constant-in-map"
    {
        RuleClass::Type
    } else if rule.starts_with("avoid-")
        || rule.starts_with("prefer-")
        || rule.starts_with("ensure-")
        || rule.contains("naming")
        || rule.contains("identifier")
        || rule.contains("format")
        || rule.contains("style")
        || rule.contains("print")
        || rule.contains("magic-number")
        || rule.contains("long-")
        || rule.contains("nested")
        || rule.contains("duplicate-export")
    {
        RuleClass::Style
    } else {
        RuleClass::Other
    }
}

pub fn analyzer_rule_class(code: &str) -> RuleClass {
    let code = code.to_ascii_lowercase();

    if code.starts_with("unused_") || code == "dead_code" {
        RuleClass::Unused
    } else if matches!(
        code.as_str(),
        "invalid_assignment"
            | "argument_type_not_assignable"
            | "return_of_invalid_type"
            | "undefined_identifier"
            | "undefined_method"
            | "undefined_class"
            | "uri_does_not_exist"
            | "missing_required_argument"
            | "not_enough_positional_arguments"
            | "extra_positional_arguments"
            | "undefined_named_parameter"
            | "wrong_number_of_type_arguments"
            | "unchecked_use_of_nullable_value"
    ) {
        RuleClass::Type
    } else if code.contains("insecure")
        || code.contains("security")
        || code.contains("secret")
        || code.contains("credential")
        || code.contains("password")
        || code.contains("token")
    {
        RuleClass::Security
    } else if matches!(
        code.as_str(),
        "use_build_context_synchronously"
            | "unawaited_futures"
            | "discarded_futures"
            | "cancel_subscriptions"
            | "close_sinks"
    ) {
        RuleClass::Behavioral
    } else if code.starts_with("avoid_")
        || code.starts_with("prefer_")
        || code.starts_with("unnecessary_")
        || code.starts_with("camel_case")
        || code.starts_with("non_constant")
        || code == "file_names"
        || code == "sort_child_properties_last"
    {
        RuleClass::Style
    } else {
        RuleClass::Other
    }
}
