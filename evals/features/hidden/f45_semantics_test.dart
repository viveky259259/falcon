import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('semantic labels', (t) async {
    final handle = t.ensureSemantics();
    await boot(t);
    for (final label in ['plus', 'minus', 'times', 'divide', 'equals', 'clear', 'decimal point']) {
      expect(find.bySemanticsLabel(RegExp('^' + label + r'$', caseSensitive: false)), findsWidgets, reason: label);
    }
    handle.dispose();
  });
}
