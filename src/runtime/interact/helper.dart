(() {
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
    if (p['op'] == 'frame') {
      final s = SchedulerBinding.instance;
      return '${s.currentSystemFrameTimeStamp.inMicroseconds} ${s.hasScheduledFrame} ${s.framesEnabled} ${s.lifecycleState?.name ?? 'unknown'}';
    }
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
    if (op == 'route') {
      final names = <String>[];
      final fields = <String>[];
      const fieldTypes = <String>{'TextField', 'TextFormField', 'CupertinoTextField', 'EditableText'};
      void rv(Element e, bool cur, String? fk) {
        final w = e.widget;
        final t = tn(w);
        var c = cur;
        var k = fk;
        if (t == '_ModalScopeStatus') {
          try {
            final dynamic s = w;
            final dynamic r = s.route;
            final String kind = '${r.runtimeType}'.split('<').first;
            c = cur && s.isCurrent == true;
            if (c) names.add(clean(r.settings.name ?? '(unnamed $kind)'));
          } catch (_) {}
        }
        if (fieldTypes.contains(t) && w.key != null && w.key is! GlobalKey) k = keyOf(w);
        if (t == 'EditableText') {
          if (c) fields.add(['FIELD', clean(k), clean(txt(w))].join(sep));
          return;
        }
        e.visitChildren((x) => rv(x, c, k));
      }
      rv(root, true, null);
      return (<String>[(<String>['ROUTE', ...names]).join(sep), ...fields]).join(rs);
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
        k.r.width.toStringAsFixed(1), k.r.height.toStringAsFixed(1), hit(k.ro, k.r), clean(keyOf(k.el.widget))].join(sep));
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
})()
