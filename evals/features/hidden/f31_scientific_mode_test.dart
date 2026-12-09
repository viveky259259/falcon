import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('scientific toggle', (t) async {
    await boot(t);
    expect(find.byKey(const Key('btn_sin')), findsNothing);
    await tapKey(t, 'btn_scientific');
    expect(find.byKey(const Key('btn_sin')), findsOneWidget);
  });
}
