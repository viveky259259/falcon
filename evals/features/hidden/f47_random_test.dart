import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('random in [0, 1)', (t) async {
    await run(t, ['btn_scientific', 'btn_rand']);
    final v = double.parse(display(t));
    expect(v >= 0 && v < 1, isTrue);
  });
}
