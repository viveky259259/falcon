import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('12²', (t) async {
    expect(await run(t, ['btn_1', 'btn_2', 'btn_square']), '144');
  });
  testWidgets('1.5²', (t) async {
    expect(await run(t, ['btn_1', 'btn_dot', 'btn_5', 'btn_square']), '2.25');
  });
}
