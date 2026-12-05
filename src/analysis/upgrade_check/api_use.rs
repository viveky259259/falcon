//! Where a deprecated API is really used, as opposed to a same-named local
//! variable, parameter or field of an unrelated class.

/// The Flutter type a deprecated property belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Owner {
    ThemeData,
    TextTheme,
}

/// How a deprecated API shows up in code.
#[derive(Debug, Clone, Copy)]
pub(super) enum ApiUse {
    /// A constructor or function call: `Name(`, optionally import-prefixed.
    Call(&'static str),
    /// A static member call written in full: `Type.member(`.
    Static(&'static str, &'static str),
    /// A property of `owner`, read as `.name` on a receiver of that type or
    /// passed as `name:` to its constructor or `copyWith`. With
    /// `any_receiver`, `.name` on any receiver counts: the name is distinctive
    /// enough (`headline6`) that it only exists on the Flutter type.
    Property {
        name: &'static str,
        owner: Owner,
        any_receiver: bool,
    },
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// Byte offsets where `name` appears as a whole identifier in `code`.
fn ident_positions<'a>(code: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(name).filter_map(move |(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + name.len()..].chars().next();
        (!before.is_some_and(is_ident) && !after.is_some_and(is_ident)).then_some(at)
    })
}

fn next_non_space(code: &str, from: usize) -> Option<char> {
    code[from..].chars().find(|c| !c.is_whitespace())
}

fn prev_non_space(code: &str, to: usize) -> Option<char> {
    code[..to].chars().rev().find(|c| !c.is_whitespace())
}

/// Offsets in `code` where `api` is used.
pub(super) fn find_uses(code: &str, api: ApiUse) -> Vec<usize> {
    match api {
        ApiUse::Call(name) => ident_positions(code, name)
            .filter(|&at| next_non_space(code, at + name.len()) == Some('('))
            .collect(),
        ApiUse::Static(owner, member) => ident_positions(code, member)
            .filter(|&at| next_non_space(code, at + member.len()) == Some('('))
            .filter(|&at| member_receiver(code, at).is_some_and(|r| normalize(r) == owner))
            .collect(),
        ApiUse::Property {
            name,
            owner,
            any_receiver,
        } => ident_positions(code, name)
            .filter(|&at| {
                is_property_read(code, at, name, owner, any_receiver)
                    || is_named_argument(code, at, name, owner)
            })
            .collect(),
    }
}

/// `.name` read (not called) on a receiver that is `owner`.
fn is_property_read(code: &str, at: usize, name: &str, owner: Owner, any: bool) -> bool {
    if next_non_space(code, at + name.len()) == Some('(') {
        return false;
    }
    let Some(receiver) = member_receiver(code, at) else {
        return false;
    };
    let receiver = normalize(receiver);
    if receiver == "this" || receiver == "super" {
        return false;
    }
    any || receiver_is(owner, &receiver)
}

/// `name:` passed to a constructor or `copyWith` of `owner`.
fn is_named_argument(code: &str, at: usize, name: &str, owner: Owner) -> bool {
    if next_non_space(code, at + name.len()) != Some(':') {
        return false;
    }
    if !matches!(prev_non_space(code, at), Some('(') | Some(',')) {
        return false;
    }
    enclosing_callee(code, at).is_some_and(|callee| callee_builds(owner, &normalize(callee)))
}

/// The receiver text of a member access whose name starts at `at`, or `None`
/// when the name is not preceded by `.` or `?.`.
fn member_receiver(code: &str, at: usize) -> Option<&str> {
    let mut end = code[..at].trim_end().len();
    if !code[..end].ends_with('.') {
        return None;
    }
    end -= 1;
    if code[..end].ends_with('?') {
        end -= 1;
    }
    Some(expression_before(code, end))
}

/// The expression that ends at byte `end`: identifiers, `.` chains and
/// balanced `(...)`/`[...]` groups, so `Theme.of(context).textTheme` comes
/// back whole. A chain split over lines (`\n    .textTheme`) is followed.
fn expression_before(code: &str, end: usize) -> &str {
    let b = code.as_bytes();
    let mut i = end;
    while i > 0 && b[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    let stop = i;
    let mut depth = 0usize;
    while i > 0 {
        let c = b[i - 1];
        if depth > 0 {
            match c {
                b')' | b']' => depth += 1,
                b'(' | b'[' => depth -= 1,
                _ => {}
            }
        } else {
            match c {
                b')' | b']' => depth += 1,
                b'_' | b'$' | b'.' | b'?' | b'!' => {}
                c if c.is_ascii_alphanumeric() => {}
                c if c.is_ascii_whitespace() && b.get(i) == Some(&b'.') => {
                    while i > 1 && b[i - 2].is_ascii_whitespace() {
                        i -= 1;
                    }
                }
                _ => break,
            }
        }
        i -= 1;
    }
    &code[i..stop]
}

/// The callee of the call whose argument list contains offset `at`, or
/// `None` when `at` sits in a list, map or block instead.
fn enclosing_callee(code: &str, at: usize) -> Option<&str> {
    let b = code.as_bytes();
    let mut depth = 0usize;
    let mut i = at;
    while i > 0 {
        i -= 1;
        match b[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' if depth == 0 => return Some(expression_before(code, i)),
            b'[' | b'{' if depth == 0 => return None,
            b'(' | b'[' | b'{' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `expr` without argument lists, index groups, null-aware marks or spaces:
/// `Theme.of(context).textTheme` becomes `Theme.of.textTheme`.
fn normalize(expr: &str) -> String {
    let mut out = String::with_capacity(expr.len());
    let mut depth = 0usize;
    for c in expr.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            '?' | '!' => {}
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}

/// Whether a normalized receiver evaluates to `owner`: `Theme.of(context)`,
/// `theme` or `themeData` for ThemeData; `textTheme` or `primaryTextTheme`
/// for TextTheme. Custom theme classes (`AFThemeExtension.of(context)`,
/// `theme.textStyle`) do not match.
fn receiver_is(owner: Owner, receiver: &str) -> bool {
    let segments: Vec<&str> = receiver.split('.').collect();
    let last = segments.last().copied().unwrap_or("");
    if last == "of" && segments.len() >= 2 {
        return owner == Owner::ThemeData && segments[segments.len() - 2] == "Theme";
    }
    let last = last.trim_start_matches('_').to_ascii_lowercase();
    match owner {
        Owner::ThemeData => {
            (last.ends_with("theme") && !last.ends_with("texttheme")) || last.ends_with("themedata")
        }
        Owner::TextTheme => last.ends_with("texttheme"),
    }
}

/// Whether a normalized callee builds `owner`: its constructors
/// (`ThemeData(`, `ThemeData.light().copyWith(`) or `copyWith` on a value
/// of that type.
fn callee_builds(owner: Owner, callee: &str) -> bool {
    let type_name = match owner {
        Owner::ThemeData => "ThemeData",
        Owner::TextTheme => "TextTheme",
    };
    let segments: Vec<&str> = callee.split('.').collect();
    if segments.contains(&type_name) {
        return true;
    }
    match segments.split_last() {
        Some((&"copyWith", receiver)) if !receiver.is_empty() => {
            receiver_is(owner, &receiver.join("."))
        }
        _ => false,
    }
}

/// `line` with string-literal contents blanked out and any trailing `//`
/// comment removed, so text like `'pushed the button'` can't match an API.
pub(super) fn code_only(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == '\\' {
                    chars.next();
                    out.push_str("  ");
                    continue;
                }
                if c == q {
                    quote = None;
                    out.push(c);
                } else {
                    out.push(' ');
                }
            }
            None => {
                if c == '/' && chars.peek() == Some(&'/') {
                    break;
                }
                if c == '\'' || c == '"' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENT: ApiUse = ApiUse::Property {
        name: "accentColor",
        owner: Owner::ThemeData,
        any_receiver: false,
    };
    const CAPTION: ApiUse = ApiUse::Property {
        name: "caption",
        owner: Owner::TextTheme,
        any_receiver: false,
    };

    fn uses(code: &str, api: ApiUse) -> usize {
        find_uses(code, api).len()
    }

    #[test]
    fn local_variables_named_like_an_api_are_not_uses() {
        let code = "final accentColor = await getAccentColor();\n\
                    if (accentColor != null) {\n  scheme(seedColor: accentColor);\n}\n";
        assert_eq!(uses(code, ACCENT), 0);
    }

    #[test]
    fn theme_property_reads_and_arguments_are_uses() {
        assert_eq!(uses("Theme.of(context).accentColor", ACCENT), 1);
        assert_eq!(uses("final c = theme.accentColor;", ACCENT), 1);
        assert_eq!(uses("ThemeData(\n  accentColor: Colors.red,\n)", ACCENT), 1);
        assert_eq!(
            uses("Theme.of(context).copyWith(accentColor: c)", ACCENT),
            1
        );
        assert_eq!(
            uses("ThemeData.light().copyWith(\n  accentColor: c,\n)", ACCENT),
            1
        );
    }

    #[test]
    fn same_names_on_other_classes_are_not_uses() {
        assert_eq!(uses("settings.accentColor", ACCENT), 0);
        assert_eq!(uses("MyButton(accentColor: c)", ACCENT), 0);
        assert_eq!(uses("this.accentColor = c;", ACCENT), 0);
        assert_eq!(uses("theme.textStyle.caption.standard()", CAPTION), 0);
        assert_eq!(uses("AFThemeExtension.of(context).caption", CAPTION), 0);
        assert_eq!(uses("required this.caption,", CAPTION), 0);
        assert_eq!(
            uses("copyWith(caption: caption ?? this.caption)", CAPTION),
            0
        );
    }

    #[test]
    fn text_theme_members_are_uses() {
        assert_eq!(uses("Theme.of(context).textTheme.caption", CAPTION), 1);
        assert_eq!(
            uses("Theme.of(context)\n    .textTheme\n    .caption", CAPTION),
            1
        );
        assert_eq!(uses("TextTheme(caption: s)", CAPTION), 1);
        assert_eq!(uses("textTheme.copyWith(caption: s)", CAPTION), 1);
    }

    #[test]
    fn calls_match_whole_names_only() {
        let flat = ApiUse::Call("FlatButton");
        assert_eq!(uses("child: FlatButton(onPressed: f)", flat), 1);
        assert_eq!(uses("child: MyFlatButton(onPressed: f)", flat), 0);
        assert_eq!(uses("final FlatButton b;", flat), 0);
        let brightness = ApiUse::Static("ThemeData", "brightnessOf");
        assert_eq!(uses("ThemeData.brightnessOf(context)", brightness), 1);
        assert_eq!(uses("Theme.brightnessOf(context)", brightness), 0);
    }
}
