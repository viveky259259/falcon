import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('1/4', (t) async {
    expect(await run(t, ['btn_4', 'btn_reciprocal']), '0.25');
  });
  testWidgets('1/0', (t) async {
    expect(await run(t, ['btn_0', 'btn_reciprocal']), 'Error');
  });
}
