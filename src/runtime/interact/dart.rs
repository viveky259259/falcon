//! The Dart helper installed inside the running app to find and drive widgets,
//! and the parameters each step sends it.
//!
//! The helper is evaluated once per isolate (see [`install_expression`]). It
//! registers the service extension [`EXTENSION`]; every later step is a call
//! to that extension with string parameters, so nothing is compiled per step.
//! Evaluating a fresh expression for every step made the VM compile and keep
//! new code each time: about 0.3 MB per tap, which looked like a leak in the
//! app being measured.
//!
//! The helper runs in the scope of `package:flutter/src/widgets/binding.dart`,
//! whose imports put the widget, rendering, gesture and services libraries in
//! scope. Results come back as one string: records separated by `\x1e`,
//! fields by `\x1f`.

use super::Finder;

pub const FIELD_SEP: char = '\u{1f}';
/// Result of a step that ran while the app was mid-frame.
pub const BUSY: &str = "BUSY";
pub const RECORD_SEP: char = '\u{1e}';

/// The service extension the helper registers. Bump the version whenever
/// [`HELPER`] changes: an app keeps the first helper registered under a name
/// for the life of its isolate, so a newer Falcon must not reuse an old name.
pub const EXTENSION: &str = "ext.flutter.falconInteractV1";
const EXTENSION_NAME: &str = "falconInteractV1";

/// Parameters for one call to [`EXTENSION`]. Service extension parameters
/// are strings.
pub type Params = Vec<(String, String)>;

fn param(k: &str, v: impl ToString) -> (String, String) {
    (k.to_string(), v.to_string())
}

fn flag(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

/// The helper. `run(p)` performs one step described by the parameters `p`.
///
/// Flutter's `registerServiceExtension` runs the callback on the outer event
/// loop, never in the middle of a frame; `run` still returns `BUSY` if it
/// finds layout or paint in progress, and the caller retries.
///
/// Pointer, text and scroll events are delivered by a stream that calls the
/// app's handler itself, after `run` returns. No closure written here is on
/// the stack while the app's handlers run: Flutter's error reporting can't
/// parse an evaluator frame, so an exception thrown by a handler (an
/// `onPressed` that throws, say) would be replaced in the log by a
/// `stack_frame.dart` assertion.
///
/// The VM's expression compiler reads a single line, so the helper has no
/// line comments.
const HELPER: &str = r#"(() {
  final binding = WidgetsBinding.instance;
  final sep = '\u001f';
  final rs = '\u001e';
  String clean(Object? o) => '${o ?? ''}'.replaceAll(sep, ' ').replaceAll(rs, ' ').replaceAll('\n', ' ');
  String tn(Widget w) => '${w.runtimeType}'.split('<').first;
  String? txt(Widget w) {
    final t = tn(w);
    try {
      if (t == 'Text') {
        final d = (w as dynamic).data;
        if (d != null) return '$d';
        return (w as dynamic).textSpan?.toPlainText();
      }
      if (t == 'RichText') return (w as dynamic).text.toPlainText();
      if (t == 'EditableText') return (w as dynamic).controller.text;
    } catch (_) {}
    return null;
  }
  String? keyOf(Widget w) {
    final k = w.key;
    if (k == null) return null;
    if (k is ValueKey) return '${k.value}';
    return '$k';
  }
  String? tipOf(Widget w) {
    try { if (tn(w) == 'Tooltip') return '${(w as dynamic).message}'; } catch (_) {}
    return null;
  }
  String? lblOf(Widget w) {
    try { if (tn(w) == 'Semantics') return (w as dynamic).properties.label; } catch (_) {}
    return null;
  }
  bool matches(Widget w, Map<String, String> p, String pre) {
    var any = false;
    bool check(String field, bool Function(String) ok) {
      final v = p[pre + field];
      if (v == null) return true;
      any = true;
      return ok(v);
    }
    return check('text', (v) => txt(w) == v) &&
      check('text_contains', (v) => txt(w)?.contains(v) ?? false) &&
      check('key', (v) => keyOf(w) == v) &&
      check('type', (v) => tn(w) == v) &&
      check('tooltip', (v) => tipOf(w) == v) &&
      check('label', (v) => lblOf(w) == v) &&
      any;
  }
  String run(Map<String, String> p) {
    if (SchedulerBinding.instance.schedulerPhase != SchedulerPhase.idle ||
        RenderObject.debugActiveLayout != null || RenderObject.debugActivePaint != null ||
        (binding.buildOwner?.debugBuilding ?? false)) return 'BUSY';
    double d(String k) => double.parse(p[k] ?? '0');
    int i(String k) => int.parse(p[k] ?? '0');
    bool b(String k) => p[k] == '1';
    final view = binding.platformDispatcher.views.first;
    final dpr = view.devicePixelRatio;
    final screen = view.physicalSize / dpr;
    Offset? hitPoint(RenderBox ro, Rect r) {
      final v = r.intersect(Offset.zero & screen);
      if (v.width <= 0 || v.height <= 0) return null;
      final points = [v.center, Offset(v.left + v.width * 0.2, v.center.dy),
        Offset(v.left + v.width * 0.8, v.center.dy), Offset(v.center.dx, v.top + v.height * 0.25),
        Offset(v.center.dx, v.top + v.height * 0.75)];
      for (final pt in points) {
        final res = HitTestResult();
        binding.hitTestInView(res, pt, view.viewId);
        if (res.path.any((e) => e.target == ro)) return pt;
      }
      return null;
    }
    String hit(RenderBox ro, Rect r) {
      try { return hitPoint(ro, r) != null ? '1' : '0'; } catch (_) { return '?'; }
    }
    Offset tapPoint(RenderBox ro, Rect r) {
      try { return hitPoint(ro, r) ?? r.center; } catch (_) { return r.center; }
    }
    String? labelIn(Element e) {
      String? found;
      void f(Element x) {
        if (found != null) return;
        final w = x.widget;
        final s = tipOf(w) ?? txt(w) ?? lblOf(w);
        if (s != null && s.trim().isNotEmpty) { found = s; return; }
        x.visitChildren(f);
      }
      f(e);
      return found;
    }
    String at(Offset c) => 'DONE$sep${c.dx.toStringAsFixed(1)}$sep${c.dy.toStringAsFixed(1)}';
    String pointer(Offset c, bool down, bool up, void Function()? then) {
      final events = <PointerEvent>[
        if (down) PointerDownEvent(pointer: i('pid'), position: c),
        if (up) PointerUpEvent(pointer: i('pid'), position: c),
      ];
      Stream<PointerEvent>.fromIterable(events).listen(GestureBinding.instance.handlePointerEvent, onDone: then);
      return at(c);
    }
    final root = binding.rootElement;
    if (root == null) return 'ERR${sep}the app has no root element yet';
    final op = p['op'];
    if (op == 'describe') {
      final limit = i('limit');
      bool interesting(Widget w) {
        final t = tn(w);
        return t == 'Text' || t == 'RichText' || t == 'EditableText' || t == 'Tooltip' ||
          t.endsWith('Button') || t == 'Checkbox' || t == 'Switch' || t == 'Radio' || t == 'Slider' ||
          t == 'ListTile' || t == 'TextField' || t == 'TextFormField' || t == 'Tab' || t.endsWith('Chip') ||
          t == 'Image' || t == 'Icon';
      }
      final out = <String>[['SCREEN', screen.width.toStringAsFixed(1), screen.height.toStringAsFixed(1), dpr.toStringAsFixed(2)].join(sep)];
      var n = 0;
      void visit(Element e) {
        if (n >= limit) return;
        final w = e.widget;
        if (interesting(w)) {
          final ro = e.renderObject;
          if (ro is RenderBox && ro.attached && ro.hasSize) {
            final r = ro.localToGlobal(Offset.zero) & ro.size;
            if (r.overlaps(Offset.zero & screen) && r.width > 0 && r.height > 0) {
              var label = labelIn(e);
              if (label == null && tn(w) == 'Icon') { try { label = '${(w as dynamic).icon}'; } catch (_) {} }
              out.add([tn(w), clean(label), clean(keyOf(w)), r.left.toStringAsFixed(1), r.top.toStringAsFixed(1),
                r.width.toStringAsFixed(1), r.height.toStringAsFixed(1), hit(ro, r)].join(sep));
              n++;
              return;
            }
          }
        }
        e.visitChildren(visit);
      }
      visit(root);
      return out.join(rs);
    }
    if (op == 'pointer_at') return pointer(Offset(d('x'), d('y')), b('down'), b('up'), null);
    if (op == 'back') {
      Timer.run(binding.handlePopRoute);
      return 'DONE';
    }
    if (op == 'scroll_by') {
      Element? start = root;
      if (b('within')) {
        start = null;
        void sf(Element e) {
          if (start != null) return;
          if (matches(e.widget, p, 'w_')) { start = e; return; }
          e.visitChildren(sf);
        }
        sf(root);
        if (start == null) return 'ERR${sep}no widget matches `within`';
      }
      Element? sc;
      void g(Element e) {
        if (sc != null) return;
        if (tn(e.widget) == 'Scrollable') {
          final r = e.renderObject;
          final pos = ((e as StatefulElement).state as dynamic).position;
          final canScroll = pos.hasContentDimensions && pos.maxScrollExtent > pos.minScrollExtent;
          if (canScroll && r is RenderBox && r.hasSize && (r.localToGlobal(Offset.zero) & r.size).overlaps(Offset.zero & screen)) { sc = e; return; }
        }
        e.visitChildren(g);
      }
      g(start!);
      if (sc == null) return 'ERR${sep}nothing on screen can scroll';
      final st = (sc! as StatefulElement).state as dynamic;
      final pos = st.position;
      final dir = '${st.widget.axisDirection}';
      final vertical = dir.contains('down') || dir.contains('up');
      final double step = vertical ? d('dy') : d('dx');
      final double dist = b('pages') ? step * pos.viewportDimension : step;
      final double before = pos.pixels;
      final double to = (before + dist).clamp(pos.minScrollExtent, pos.maxScrollExtent).toDouble();
      Stream<double>.fromIterable(<double>[to]).listen(pos.jumpTo);
      return 'DONE$sep${before.toStringAsFixed(1)}$sep${to.toStringAsFixed(1)}';
    }
    if (op != 'find') return 'ERR${sep}unknown step $op';
    final found = <Element>[];
    void visit(Element e) {
      if (matches(e.widget, p, 'f_')) { found.add(e); return; }
      e.visitChildren(visit);
    }
    visit(root);
    final cands = <({Element el, RenderBox ro, Offset c, Rect r})>[];
    for (final e in found) {
      final ro = e.renderObject;
      if (ro is! RenderBox || !ro.attached || !ro.hasSize) continue;
      final r = ro.localToGlobal(Offset.zero) & ro.size;
      if (b('onscreen') && !r.overlaps(Offset.zero & screen)) continue;
      cands.add((el: e, ro: ro, c: tapPoint(ro, r), r: r));
    }
    final act = p['act'];
    if (act != null) {
      final ix = i('act_index');
      if (ix >= cands.length) return 'ERR${sep}match $ix is gone';
      final el = cands[ix].el;
      final ro = cands[ix].ro;
      final c = cands[ix].c;
      if (act == 'pointer') return pointer(c, b('down'), b('up'), null);
      if (act == 'show') {
        Timer.run(ro.showOnScreen);
        return at(c);
      }
      if (act != 'type') return 'ERR${sep}unknown action $act';
      List<Element> fields(Element from) {
        final out = <Element>[];
        void f(Element e) {
          if (tn(e.widget) == 'EditableText') { out.add(e); return; }
          e.visitChildren(f);
        }
        f(from);
        return out;
      }
      Element? ed;
      var many = false;
      void pick(List<Element> xs) { if (xs.length == 1) ed = xs.first; if (xs.length > 1) many = true; }
      pick(fields(el));
      if (ed == null && !many) {
        var depth = 0;
        el.visitAncestorElements((a) {
          pick(fields(a));
          depth++;
          return ed == null && !many && depth < 8;
        });
      }
      if (many) return 'ERR${sep}several text fields are near the match; find the field itself (its key, hint text or type TextField)';
      if (ed == null) return 'ERR${sep}no text field at or around the match';
      final fr = ed!.renderObject;
      final fc = fr is RenderBox && fr.hasSize ? fr.localToGlobal(fr.size.center(Offset.zero)) : c;
      final st = (ed! as StatefulElement).state as dynamic;
      final t = p['text'] ?? '';
      final submit = b('submit');
      void done() { if (submit) Stream<TextInputAction>.fromIterable(<TextInputAction>[TextInputAction.done]).listen(st.performAction); }
      void enter() { Stream<TextEditingValue>.fromIterable(<TextEditingValue>[TextEditingValue(text: t, selection: TextSelection.collapsed(offset: t.length))]).listen(st.updateEditingValue, onDone: done); }
      return pointer(fc, true, true, enter);
    }
    final out = <String>['OK'];
    for (final k in cands) {
      out.add([tn(k.el.widget), clean(labelIn(k.el)), k.r.left.toStringAsFixed(1), k.r.top.toStringAsFixed(1),
        k.r.width.toStringAsFixed(1), k.r.height.toStringAsFixed(1), hit(k.ro, k.r)].join(sep));
    }
    return out.join(rs);
  }
  try {
    binding.registerServiceExtension(name: 'EXTENSION_NAME', callback: (Map<String, String> p) async {
      String v;
      try { v = run(p); } catch (e) { v = 'ERR$sep${clean(e)}'; }
      return <String, dynamic>{'value': v};
    });
  } catch (e) {
    if (!'$e'.contains('already registered')) rethrow;
  }
  return 'READY';
})()"#;

/// The expression that installs the helper. Evaluate it once per isolate.
pub fn install_expression() -> String {
    HELPER.replace("EXTENSION_NAME", EXTENSION_NAME)
}

/// Add `finder`'s fields to `params` under `prefix` (`f_` for the widget to
/// act on, `w_` for a scroll's `within`).
fn finder_params(params: &mut Params, finder: &Finder, prefix: &str) {
    let fields = [
        ("text", &finder.text),
        ("text_contains", &finder.text_contains),
        ("key", &finder.key),
        ("type", &finder.type_name),
        ("tooltip", &finder.tooltip),
        ("label", &finder.label),
    ];
    for (name, value) in fields {
        if let Some(v) = value {
            params.push(param(&format!("{prefix}{name}"), v));
        }
    }
}

/// What to do to the chosen match in [`find`].
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Pointer down and/or up at the match, with pointer id `pid`.
    Pointer { pid: u32, down: bool, up: bool },
    /// Focus the text field at the match and replace its text.
    Type {
        pid: u32,
        text: String,
        submit: bool,
    },
    /// Scroll the match into view.
    Show,
}

/// Describe what is on screen: text, buttons, fields and controls, outermost
/// first. First record is `SCREEN, width, height, dpr`; then one record per
/// element: `type, label, key, x, y, w, h, hittable`.
pub fn describe(limit: usize) -> Params {
    vec![param("op", "describe"), param("limit", limit)]
}

/// Find widgets matching `finder`, outermost match only. Returns `OK` then one
/// record per candidate: `type, label, x, y, w, h, hittable`. A candidate is
/// hittable when a pointer at its centre or one of four inner points reaches
/// it (overlays often cover only the centre). With `act`, performs it on the
/// candidate at that index instead and returns `DONE, x, y`.
pub fn find(finder: &Finder, onscreen_only: bool, act: Option<(usize, &Act)>) -> Params {
    let mut p = vec![param("op", "find"), param("onscreen", flag(onscreen_only))];
    finder_params(&mut p, finder, "f_");
    if let Some((index, act)) = act {
        p.push(param("act_index", index));
        match act {
            Act::Pointer { pid, down, up } => {
                p.extend([
                    param("act", "pointer"),
                    param("pid", pid),
                    param("down", flag(*down)),
                    param("up", flag(*up)),
                ]);
            }
            Act::Type { pid, text, submit } => {
                p.extend([
                    param("act", "type"),
                    param("pid", pid),
                    param("text", text),
                    param("submit", flag(*submit)),
                ]);
            }
            Act::Show => p.push(param("act", "show")),
        }
    }
    p
}

/// Pointer down and/or up at a raw logical-pixel position.
pub fn pointer_at(pid: u32, x: f64, y: f64, down: bool, up: bool) -> Params {
    vec![
        param("op", "pointer_at"),
        param("pid", pid),
        param("x", x),
        param("y", y),
        param("down", flag(down)),
        param("up", flag(up)),
    ]
}

/// Scroll the first on-screen `Scrollable` that can scroll (inside `within`,
/// or anywhere) along its axis by `dx`/`dy` logical pixels, or by that many
/// viewport heights when `pages` is set. Returns `DONE, before, after`.
pub fn scroll_by(within: Option<&Finder>, dx: f64, dy: f64, pages: bool) -> Params {
    let mut p = vec![
        param("op", "scroll_by"),
        param("dx", dx),
        param("dy", dy),
        param("pages", flag(pages)),
        param("within", flag(within.is_some())),
    ];
    if let Some(f) = within {
        finder_params(&mut p, f, "w_");
    }
    p
}

/// Pop the current route, like the system back button.
pub fn back() -> Params {
    vec![param("op", "back")]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(p: &'a Params, k: &str) -> Option<&'a str> {
        p.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn finder_fields_are_sent_under_their_prefix() {
        let f = Finder {
            text: Some("it's $5".into()),
            type_name: Some("ElevatedButton".into()),
            ..Finder::default()
        };
        let p = find(&f, true, None);
        assert_eq!(get(&p, "f_text"), Some("it's $5"));
        assert_eq!(get(&p, "f_type"), Some("ElevatedButton"));
        assert_eq!(get(&p, "f_key"), None);
        assert_eq!(get(&p, "onscreen"), Some("1"));
        assert_eq!(get(&p, "act"), None);
        let s = scroll_by(Some(&f), 0.0, 300.0, false);
        assert_eq!(get(&s, "w_text"), Some("it's $5"));
        assert_eq!(get(&s, "within"), Some("1"));
    }

    #[test]
    fn find_only_acts_with_an_index() {
        let f = Finder {
            tooltip: Some("Increment".into()),
            ..Finder::default()
        };
        let tap = Act::Pointer {
            pid: 7,
            down: true,
            up: true,
        };
        let p = find(&f, true, Some((2, &tap)));
        assert_eq!(get(&p, "act"), Some("pointer"));
        assert_eq!(get(&p, "act_index"), Some("2"));
        assert_eq!(get(&p, "pid"), Some("7"));
        let typing = Act::Type {
            pid: 8,
            text: "hello".into(),
            submit: true,
        };
        let p = find(&f, true, Some((0, &typing)));
        assert_eq!(get(&p, "text"), Some("hello"));
        assert_eq!(get(&p, "submit"), Some("1"));
    }

    #[test]
    fn helper_registers_the_versioned_extension() {
        let helper = install_expression();
        assert!(EXTENSION.ends_with(EXTENSION_NAME));
        assert!(helper.contains(&format!("name: '{EXTENSION_NAME}'")));
        assert!(!helper.contains("EXTENSION_NAME"));
    }

    /// The VM's expression compiler reads one line, so the helper is joined
    /// with spaces; a `//` comment would swallow the rest of it.
    #[test]
    fn helper_has_no_line_comments() {
        for line in HELPER.lines() {
            let code = line.trim_start();
            assert!(!code.starts_with("//"), "line comment in helper: {line}");
        }
    }

    /// A closure written in the helper shows up in stack traces as
    /// `Eval.<anonymous closure> ()`, which Flutter's error reporting can't
    /// parse; a handler that throws under one loses its real exception.
    #[test]
    fn app_handlers_never_run_under_a_helper_closure() {
        assert!(!HELPER.contains("Timer.run(()"));
        for call in [
            "handlePointerEvent(",
            "updateEditingValue(",
            "performAction(",
            "jumpTo(",
            "handlePopRoute(",
            "showOnScreen(",
        ] {
            assert!(
                !HELPER.contains(call),
                "`{call}` is called from a closure in the helper"
            );
        }
        assert!(
            HELPER.contains(".listen(GestureBinding.instance.handlePointerEvent, onDone: then)")
        );
        assert!(HELPER.contains(".listen(st.updateEditingValue, onDone: done)"));
    }
}
