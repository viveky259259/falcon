//! Widget discovery parsing: class detection, constructor parameters and
//! default values for required parameters.

use super::*;

pub(super) fn parse_widgets_from_file(
    content: &str,
    file_path: &Path,
) -> Result<Vec<DiscoveredWidget>> {
    let mut widgets = Vec::new();
    let lines: Vec<&str> = content.lines().collect();

    for (idx, line) in lines.iter().enumerate() {
        if let Some(widget_type) = detect_widget_type(line) {
            if let Some(class_name) = extract_class_name(line) {
                let mut params = extract_constructor_params(&lines, idx)?;
                for param in params.iter_mut().filter(|p| p.type_name.is_empty()) {
                    if let Some(t) = field_type(&lines, idx, &param.name) {
                        param.default_value = infer_default_value(&t);
                        param.type_name = t;
                    }
                }
                widgets.push(DiscoveredWidget {
                    name: class_name,
                    file: file_path.to_path_buf(),
                    widget_type,
                    params,
                });
            }
        }
    }

    Ok(widgets)
}

pub(super) fn detect_widget_type(line: &str) -> Option<WidgetType> {
    if line.contains("extends StatelessWidget") {
        Some(WidgetType::Stateless)
    } else if line.contains("extends StatefulWidget") {
        Some(WidgetType::Stateful)
    } else if line.contains("extends ConsumerWidget") {
        Some(WidgetType::Consumer)
    } else {
        None
    }
}

pub(super) fn extract_class_name(line: &str) -> Option<String> {
    // Match: class ClassName extends WidgetType
    let line_trimmed = line.trim();
    if !line_trimmed.starts_with("class ") {
        return None;
    }

    let after_class = &line_trimmed[6..];
    if let Some(space_idx) = after_class.find(' ') {
        return Some(after_class[..space_idx].to_string());
    }

    None
}

pub(super) fn extract_constructor_params(
    lines: &[&str],
    class_line_idx: usize,
) -> Result<Vec<WidgetParam>> {
    let params = Vec::new();

    // Find constructor: look for class_name({
    for idx in class_line_idx..lines.len() {
        let line = lines[idx];

        // Look for constructor
        if (line.contains("const ") || idx == class_line_idx) && line.find('(').is_some() {
            // Collect full parameter list
            let mut param_content = String::new();
            let mut brace_count = 0;
            let mut in_params = false;

            for check_line in lines.iter().skip(idx) {
                for ch in check_line.chars() {
                    match ch {
                        '(' => {
                            in_params = true;
                            brace_count += 1;
                        }
                        ')' => {
                            brace_count -= 1;
                            if brace_count == 0 && in_params {
                                return Ok(parse_params(&param_content));
                            }
                        }
                        _ if in_params && brace_count > 0 => {
                            param_content.push(ch);
                        }
                        _ => {}
                    }
                }
                if brace_count == 0 && in_params {
                    break;
                }
            }
        }
    }

    Ok(params)
}

pub(super) fn parse_params(param_str: &str) -> Vec<WidgetParam> {
    let mut params = Vec::new();

    // Split by comma, but respect nested braces
    let mut current_param = String::new();
    let mut brace_depth = 0;
    // `None` before any `{...}` / `[...]` group: positional parameters.
    let mut group: Option<char> = None;
    let push = |text: &str, group: Option<char>, params: &mut Vec<WidgetParam>| {
        if let Some(mut param) = parse_single_param(text) {
            param.is_named = group == Some('{');
            // Positional parameters outside `[...]` must always be passed.
            if group.is_none() {
                param.is_required = true;
            }
            params.push(param);
        }
    };

    for ch in param_str.chars() {
        match ch {
            // The `{...}` / `[...]` around named or optional parameters is a
            // group, not nesting: split on the commas inside it.
            '{' | '[' if brace_depth == 0 && current_param.trim().is_empty() => {
                group = Some(ch);
            }
            '}' | ']' if brace_depth == 0 => {}
            '{' | '<' => {
                brace_depth += 1;
                current_param.push(ch);
            }
            '}' | '>' => {
                brace_depth -= 1;
                current_param.push(ch);
            }
            ',' if brace_depth == 0 => {
                if !current_param.trim().is_empty() {
                    push(current_param.trim(), group, &mut params);
                }
                current_param.clear();
            }
            _ => current_param.push(ch),
        }
    }

    if !current_param.trim().is_empty() {
        push(current_param.trim(), group, &mut params);
    }

    params
}

pub(super) fn parse_single_param(param_str: &str) -> Option<WidgetParam> {
    let trimmed = param_str.trim();
    if trimmed.is_empty() {
        return None;
    }

    let is_required = trimmed.starts_with("required ");
    let param_str = if is_required {
        trimmed[9..].trim()
    } else {
        trimmed
    };

    // Parse: type name [= default]
    let parts: Vec<&str> = param_str.split('=').collect();
    let type_and_name = parts[0].trim();

    let (type_name, name) = {
        let tokens: Vec<&str> = type_and_name.split_whitespace().collect();
        match tokens.as_slice() {
            // `this.title`: the type comes from the field (filled in later).
            [single] if single.starts_with("this.") => {
                (String::new(), single["this.".len()..].to_string())
            }
            // `super.key` and friends are forwarded and always optional here.
            [single] if single.starts_with("super.") && !is_required => return None,
            [single] if single.starts_with("super.") => {
                (String::new(), single["super.".len()..].to_string())
            }
            [first, .., last] => (first.to_string(), last.to_string()),
            _ => return None,
        }
    };

    let default_value = if parts.len() > 1 {
        parts[1].trim().to_string()
    } else {
        infer_default_value(&type_name)
    };

    Some(WidgetParam {
        is_named: true,
        name,
        type_name,
        is_required,
        default_value,
    })
}

pub(super) fn infer_default_value(type_name: &str) -> String {
    match type_name {
        "String" => "'Test String'".to_string(),
        "int" => "0".to_string(),
        "double" => "0.0".to_string(),
        "bool" => "false".to_string(),
        "Widget" => "const SizedBox()".to_string(),
        t if t.starts_with("List<") => "const []".to_string(),
        t if t.ends_with("?") => "null".to_string(),
        t if t.contains("Callback") || t.contains("Function") => "() {}".to_string(),
        t if t.contains("Color") => "Colors.black".to_string(),
        t if t.contains("TextStyle") => "const TextStyle()".to_string(),
        t if t.contains("EdgeInsets") => "EdgeInsets.zero".to_string(),
        _ => "null".to_string(),
    }
}

/// Type of the field `name` declared in the class starting at `class_idx`
/// (`final String title;`), used for `this.title` constructor parameters.
pub(super) fn field_type(lines: &[&str], class_idx: usize, name: &str) -> Option<String> {
    for line in lines.iter().skip(class_idx + 1) {
        let trimmed = line.trim();
        if trimmed.starts_with("class ") {
            break;
        }
        let Some(decl) = trimmed.strip_suffix(';') else {
            continue;
        };
        let tokens: Vec<&str> = decl.split_whitespace().collect();
        if tokens.len() < 2 || tokens[tokens.len() - 1] != name || decl.contains('=') {
            continue;
        }
        let type_tokens: Vec<&str> = tokens[..tokens.len() - 1]
            .iter()
            .copied()
            .filter(|t| !matches!(*t, "final" | "late" | "static" | "const"))
            .collect();
        if !type_tokens.is_empty() {
            return Some(type_tokens.join(" "));
        }
    }
    None
}

/// A value a generated test can pass for a required parameter, or `None` when
/// any guess would not compile (an unknown non-nullable type).
pub(super) fn required_value(param: &WidgetParam) -> Option<String> {
    if !param.is_required {
        return Some(String::new());
    }
    let t = param.type_name.as_str();
    if t.is_empty() {
        return None;
    }
    if t.ends_with('?') {
        return Some("null".to_string());
    }
    if matches!(t, "VoidCallback" | "GestureTapCallback" | "void Function()") {
        return Some("() {}".to_string());
    }
    if t.starts_with("ValueChanged<") || t.starts_with("ValueSetter<") {
        return Some("(_) {}".to_string());
    }
    if t.contains("Callback") || t.contains("Function") {
        return None;
    }
    let value = infer_default_value(t);
    (value != "null").then_some(value)
}
